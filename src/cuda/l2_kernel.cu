// Arithmetic-equivalent mont96 walks with a coalesced 12-byte prefix per
// state. Scratch is intentionally in device memory (L2-sized on the 4090),
// rather than dynamically indexed per-thread prefix/difference arrays.
#ifdef __CUDACC__
extern "C" __global__ void l2_walk(W *states,u32 *prefix,const W *table,const Params *params,
    W *output,u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    const Params c=*params;
    for(u32 step=0;step<iterations;++step){
        U product=c.one;
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=0;i<BATCH-1;++i){
            W w=walks.get(i),t=table[branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(!inf(w)&&!inf(t)&&!eq(diff,zero()))product=mul(product,diff,c);
            l2_prefix_set(prefix,tid,threads,i,product);
        }
        // The final product is inverted, but its prefix is never read back.
        W last=walks.get(BATCH-1),last_jump=table[branch(last)];
        U last_diff=sub(last_jump.x,last.x,c.p);
        if(!inf(last)&&!inf(last_jump)&&!eq(last_diff,zero()))product=mul(product,last_diff,c);
        U inverse=inv(product,c);
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=BATCH-1;i>=0;--i){
            W w=walks.get(i),t=table[branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(inf(w)||inf(t)||eq(diff,zero())){
                w=pointadd(w,t,c);
            }else{
                U den_inverse=mul(inverse,i?l2_prefix_get(prefix,tid,threads,i-1):c.one,c);
                inverse=mul(inverse,diff,c);
                U slope=mul(sub(t.y,w.y,c.p),den_inverse,c);
                U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
                w=W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)};
            }
            walks.set(i,w);
            if(!inf(w)&&(w.x.v[0]&mask)==0){
                u32 slot=atomicAdd(count,1u);
                if(slot<capacity)output[slot]=w;else atomicExch(overflow,1u);
            }
        }
    }
}
// BN-96's cubic map preserves y, and negation changes only its sign. The
// minimum of y and -y is therefore a six-orbit-invariant DP predicate. Keep
// the fast ordinary walk; the rare emitted endpoints are canonicalized on the
// host, where their coefficient relation is transformed and checked exactly.
extern "C" __global__ void l2_walk_endpoint_orbit(W *states,u32 *prefix,const W *table,const Params *params,
    W *output,u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    const Params c=*params;
    for(u32 step=0;step<iterations;++step){
        U product=c.one;
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=0;i<BATCH-1;++i){
            W w=walks.get(i),t=table[branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(!inf(w)&&!inf(t)&&!eq(diff,zero()))product=mul(product,diff,c);
            l2_prefix_set(prefix,tid,threads,i,product);
        }
        W last=walks.get(BATCH-1),last_jump=table[branch(last)];
        U last_diff=sub(last_jump.x,last.x,c.p);
        if(!inf(last)&&!inf(last_jump)&&!eq(last_diff,zero()))product=mul(product,last_diff,c);
        U inverse=inv(product,c);
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=BATCH-1;i>=0;--i){
            W w=walks.get(i),t=table[branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(inf(w)||inf(t)||eq(diff,zero()))w=pointadd(w,t,c);
            else{
                U den_inverse=mul(inverse,i?l2_prefix_get(prefix,tid,threads,i-1):c.one,c);
                inverse=mul(inverse,diff,c);
                U slope=mul(sub(t.y,w.y,c.p),den_inverse,c);
                U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
                w=W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)};
            }
            walks.set(i,w);
            if(!inf(w)){
                U negative_y=sub(zero(),w.y,c.p);
                U canonical_y=ge(negative_y,w.y)?w.y:negative_y;
                if((canonical_y.v[0]&mask)==0){
                    u32 slot=atomicAdd(count,1u);
                    if(slot<capacity)output[slot]=w;else atomicExch(overflow,1u);
                }
            }
        }
    }
}
#endif

// The two-point quotient needs only a conditional sign change. Keep the
// coefficient basis in a one-bit phase and use the same short-cycle escape as
// the cubic quotient; the CPU converts emitted phases back to ordinary walks.
__device__ __forceinline__ u32 cubic_fingerprint(U x);
__device__ __forceinline__ u32 cubic_tag(W w,u32 phase);
__device__ __forceinline__ u32 negation_canonical(W &w,u32 phase,const Params &c){
    if(inf(w))return phase;
    U ny=sub(zero(),w.y,c.p);
    if(!ge(ny,w.y)){w.y=ny;phase^=1u;}
    return phase;
}
#ifdef __CUDACC__
extern "C" __global__ void l2_canonicalize_initial_negation(W *states,u32 *phases,
    const Params *params,u32 threads,U unused_beta){
    (void)unused_beta;
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    const Params c=*params;
    for(int i=0;i<BATCH;++i){
        W w=walks.get(i);u32 phase=negation_canonical(w,0,c);
        walks.set(i,w);phases[i*threads+tid]=cubic_tag(w,phase);
    }
}
extern "C" __global__ void l2_walk_negation_orbit(W *states,u32 *prefix,u32 *phases,
    const W *table,const Params *params,W *output,u32 *output_phases,
    u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask,U unused_beta){
    (void)unused_beta;
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    const Params c=*params;
    for(u32 step=0;step<iterations;++step){
        U product=c.one;
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=0;i<BATCH;++i){
            W w=walks.get(i);
            u32 phase=phases[i*threads+tid]&1u;
            W t=table[phase*64+branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(!inf(w)&&!inf(t)&&!eq(diff,zero()))product=mul(product,diff,c);
            l2_prefix_set(prefix,tid,threads,i,product);
        }
        U inverse=inv(product,c);
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=BATCH-1;i>=0;--i){
            W w=walks.get(i);
            u32 tag=phases[i*threads+tid];
            u32 phase=tag&1u;
            W old=w;u32 old_phase=phase;
            W t=table[phase*64+branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(inf(w)||inf(t)||eq(diff,zero())){
                w=pointadd(w,t,c);
            }else{
                U den_inverse=mul(inverse,i?l2_prefix_get(prefix,tid,threads,i-1):c.one,c);
                inverse=mul(inverse,diff,c);
                U slope=mul(sub(t.y,w.y,c.p),den_inverse,c);
                U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
                w=W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)};
            }
            phase=negation_canonical(w,phase,c);
            u32 hash=cubic_fingerprint(w.x);
            bool escape=!inf(w)&&(branch(w)==branch(old)||hash==(tag>>8));
            if(escape){
                w=pointadd(old,old,c);
                phase=negation_canonical(w,old_phase,c);
                tag=cubic_tag(w,phase);
            }else{
                u32 age=(tag>>3)&31u;
                if(age==31u)tag=(hash<<8)|phase;
                else tag=(tag&0xffffff00u)|((age+1u)<<3)|phase;
            }
            walks.set(i,w);phases[i*threads+tid]=tag;
            if(!inf(w)&&(w.x.v[0]&mask)==0){
                u32 slot=atomicAdd(count,1u);
                if(slot<capacity){output[slot]=w;output_phases[slot]=phase;}
                else atomicExch(overflow,1u);
            }
        }
    }
}
#endif

// Canonicalize every physical point so the next branch and jump are identical
// for all six orbit representatives. The phase tracks the automorphism from
// the stored coefficient basis to this physical point. Jump coefficients are
// precomputed in each inverse phase on the CPU, so no scalar multiplication
// is needed in the GPU hot path.
// A phase tag also carries a 24-bit fingerprint and five-bit age for a
// short-cycle anchor. This reuses the existing phase word: no extra global
// memory traffic or per-lane point storage is needed. A false fingerprint
// match merely takes a valid deterministic doubling escape.
__device__ __forceinline__ u32 cubic_fingerprint(U x){
    u32 h=x.v[0]^((x.v[1]<<11)|(x.v[1]>>21))^((x.v[2]<<23)|(x.v[2]>>9));
    h*=0x9e3779b1u;h^=h>>16;return h&0xffffffu;
}
__device__ __forceinline__ u32 cubic_tag(W w,u32 phase){
    return (cubic_fingerprint(w.x)<<8)|phase;
}
__device__ __forceinline__ u32 cubic_canonical(W &w,u32 phase,const Params &c,U beta){
    if(inf(w))return phase;
    // beta^2 + beta + 1 = 0. Montgomery coordinates preserve addition, so
    // the third orbit x-coordinate needs no second field multiplication.
    U x1=mul(w.x,beta,c),x2=sub(sub(zero(),w.x,c.p),x1,c.p);
    u32 turn=0;
    if(!ge(x1,w.x)){w.x=x1;turn=1;}
    if(!ge(x2,w.x)){w.x=x2;turn=2;}
    U ny=sub(zero(),w.y,c.p);
    u32 sign=phase/3;
    if(!ge(ny,w.y)){w.y=ny;sign^=1;}
    return ((phase%3+turn)%3)+3*sign;
}
#ifdef __CUDACC__
extern "C" __global__ void l2_canonicalize_initial(W *states,u32 *phases,const Params *params,
    u32 threads,U beta){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    const Params c=*params;
    for(int i=0;i<BATCH;++i){
        W w=walks.get(i);u32 phase=cubic_canonical(w,0,c,beta);
        walks.set(i,w);phases[i*threads+tid]=cubic_tag(w,phase);
    }
}
extern "C" __global__ void l2_walk_cubic_orbit(W *states,u32 *prefix,u32 *phases,
    const W *table,const Params *params,W *output,u32 *output_phases,
    u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask,U beta){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    const Params c=*params;
    for(u32 step=0;step<iterations;++step){
        U product=c.one;
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=0;i<BATCH;++i){
            W w=walks.get(i);
            u32 phase=phases[i*threads+tid]&7u;
            W t=table[phase*64+branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(!inf(w)&&!inf(t)&&!eq(diff,zero()))product=mul(product,diff,c);
            l2_prefix_set(prefix,tid,threads,i,product);
        }
        U inverse=inv(product,c);
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=BATCH-1;i>=0;--i){
            W w=walks.get(i);
            u32 tag=phases[i*threads+tid];
            u32 phase=tag&7u;
            W old=w;u32 old_phase=phase;
            W t=table[phase*64+branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(inf(w)||inf(t)||eq(diff,zero())){
                w=pointadd(w,t,c);
            }else{
                U den_inverse=mul(inverse,i?l2_prefix_get(prefix,tid,threads,i-1):c.one,c);
                inverse=mul(inverse,diff,c);
                U slope=mul(sub(t.y,w.y,c.p),den_inverse,c);
                U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
                w=W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)};
            }
            phase=cubic_canonical(w,phase,c,beta);
            // Bos-Kleinjung-Lenstra correction catches repeated branches.
            // The rolling anchor also catches short cycles with changing
            // branches, which otherwise exhaust the useful GPU walks.
            u32 hash=cubic_fingerprint(w.x);
            bool escape=!inf(w)&&(branch(w)==branch(old)||hash==(tag>>8));
            if(escape){
                w=pointadd(old,old,c);
                phase=cubic_canonical(w,old_phase,c,beta);
                tag=cubic_tag(w,phase);
            }else{
                u32 age=(tag>>3)&31u;
                if(age==31u)tag=(hash<<8)|phase;
                else tag=(tag&0xffffff00u)|((age+1u)<<3)|phase;
            }
            walks.set(i,w);phases[i*threads+tid]=tag;
            if(!inf(w)&&(w.x.v[0]&mask)==0){
                u32 slot=atomicAdd(count,1u);
                if(slot<capacity){output[slot]=w;output_phases[slot]=phase;}
                else atomicExch(overflow,1u);
            }
        }
    }
}
#endif
