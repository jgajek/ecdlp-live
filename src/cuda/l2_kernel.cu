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

// BN-96's cubic map keeps y fixed, and point negation changes only its sign.
// Squared y is invariant under the full six-point orbit, so one field square
// suffices for the distinguished-point predicate. Host code canonicalizes
// emitted points and adjusts coefficients before collision lookup.
__device__ __forceinline__ bool cubic_orbit_dp(W w,const Params &c,u32 mask){
    if(inf(w))return false;
    U y2=mul(w.y,w.y,c);
    return (y2.v[0]&mask)==0;
}
#ifdef __CUDACC__
extern "C" __global__ void l2_walk_cubic_orbit(W *states,u32 *prefix,const W *table,const Params *params,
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
            if(cubic_orbit_dp(w,c,mask)){
                u32 slot=atomicAdd(count,1u);
                if(slot<capacity)output[slot]=w;else atomicExch(overflow,1u);
            }
        }
    }
}
#endif
