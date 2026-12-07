// Emulate only launch indices and atomics, so CPU tests execute the exact
// production kernel's indexing/output logic as well as its arithmetic.
#define __CUDACC__
#define __device__
#define __global__
#define __forceinline__ inline
struct Index { unsigned int x; };
static Index blockIdx,blockDim,threadIdx;
inline unsigned int atomicAdd(unsigned int *p,unsigned int v) { unsigned int old=*p; *p+=v; return old; }
inline unsigned int atomicExch(unsigned int *p,unsigned int v) { unsigned int old=*p; *p=v; return old; }
#include "cuda_kernel.cu"
extern "C" void host_arithmetic(const U *a,const U *b,U *out,const Params *params,u32 n) {
    for(u32 i=0;i<n;++i) {
        out[4*i]=mul(a[i],b[i],*params); out[4*i+1]=add(a[i],b[i],params->p);
        out[4*i+2]=sub(a[i],b[i],params->p); out[4*i+3]=inv(a[i],*params);
    }
}
extern "C" void host_batch(W *w,const W *table,const Params *params) { batch(w,table,*params); }
extern "C" void host_walk(u32 *states,const W *table,const Params *params,W *output,
                          u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask) {
    blockDim.x=128;
    for(u32 tid=0;tid<threads;++tid) {
        blockIdx.x=tid/128;threadIdx.x=tid%128;
        walk((W*)states,table,params,output,count,overflow,capacity,threads,iterations,mask);
    }
}
