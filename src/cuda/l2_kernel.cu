// Arithmetic-equivalent mont96 walks with a coalesced 12-byte prefix per
// state. Scratch is intentionally in device memory (L2-sized on the 4090),
// rather than dynamically indexed per-thread prefix/difference arrays.
__device__ __forceinline__ void l2_prefix_set(u32 *p,u32 tid,u32 threads,int i,U value){
    for(int j=0;j<3;++j)p[(i*3+j)*threads+tid]=value.v[j];
}
__device__ __forceinline__ U l2_prefix_get(u32 *p,u32 tid,u32 threads,int i){
    U value;for(int j=0;j<3;++j)value.v[j]=p[(i*3+j)*threads+tid];return value;
}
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
        for(int i=0;i<BATCH;++i){
            W w=walks.get(i),t=table[branch(w)];
            U diff=sub(t.x,w.x,c.p);
            if(!inf(w)&&!inf(t)&&!eq(diff,zero()))product=mul(product,diff,c);
            l2_prefix_set(prefix,tid,threads,i,product);
        }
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
#endif

// Canonicalize every physical point so the next branch and jump are identical
// for all six orbit representatives. The phase tracks the automorphism from
// the stored coefficient basis to this physical point. Jump coefficients are
// precomputed in each inverse phase on the CPU, so no scalar multiplication
// is needed in the GPU hot path.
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
        walks.set(i,w);phases[i*threads+tid]=phase;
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
            u32 phase=phases[i*threads+tid];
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
            u32 phase=phases[i*threads+tid];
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
            // Bos-Kleinjung-Lenstra correction: a repeated branch under
            // negation can otherwise trap a lane in a short fruitless cycle.
            // Doubling the old canonical point is deterministic on the orbit.
            if(!inf(w)&&branch(w)==branch(old)){
                w=pointadd(old,old,c);
                phase=cubic_canonical(w,old_phase,c,beta);
            }
            walks.set(i,w);phases[i*threads+tid]=phase;
            if(!inf(w)&&(w.x.v[0]&mask)==0){
                u32 slot=atomicAdd(count,1u);
                if(slot<capacity){output[slot]=w;output_phases[slot]=phase;}
                else atomicExch(overflow,1u);
            }
        }
    }
}
#endif
