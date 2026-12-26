// Emulate only launch indices and atomics, so CPU tests execute the exact
// production kernel's indexing/output logic as well as its arithmetic.
#define __CUDACC__
#define __device__
#define __global__
#define __forceinline__ inline
struct Index { unsigned int x; };
static thread_local Index blockIdx,blockDim,threadIdx;
inline unsigned int atomicAdd(unsigned int *p,unsigned int v) { unsigned int old=*p; *p+=v; return old; }
inline unsigned int atomicExch(unsigned int *p,unsigned int v) { unsigned int old=*p; *p=v; return old; }
#include "cuda_kernel.cu"
inline unsigned int atomicCAS(unsigned int *p,unsigned int expected,unsigned int value) {unsigned int old=*p;if(old==expected)*p=value;return old;}
inline unsigned long long atomicCAS(unsigned long long *p,unsigned long long expected,unsigned long long value) {unsigned long long old=*p;if(old==expected)*p=value;return old;}
#include "cuda/shared_kernel_helpers.cu"
#include "cuda/bsgs_kernel.cu"
#include "cuda/l2_kernel.cu"
#include "cuda/precomp_kernel.cu"
extern "C" void host_precomp_target(const u32 *seeds,u32 *states,const Params *params,const W *q,u32 threads){
    blockDim.x=128;for(u32 tid=0;tid<threads;++tid){blockIdx.x=tid/128;threadIdx.x=tid%128;precomp_target((W*)seeds,(W*)states,params,*q,threads);}
}
extern "C" void host_precomp_walk(u32 build,u32 *states,u32 *prefix,const W *table,const Params *params,u32 *keys,u32 *values,
    u32 mask,u32 value_words,u32 *count,u32 goal,u32 *error,u32 *answer,u32 threads,u32 iterations,u32 dp_mask){
    blockDim.x=128;for(u32 tid=0;tid<threads;++tid){blockIdx.x=tid/128;threadIdx.x=tid%128;
        precomp_walk_body((W*)states,prefix,table,params,keys,values,mask,value_words,count,goal,error,answer,threads,iterations,dp_mask,build!=0);}
}
extern "C" void host_rho_sequence(u32 *states,const Params *params,const W *origin,const W *g,u32 threads) {
    blockDim.x=128;
    for(u32 tid=0;tid<threads;++tid){blockIdx.x=tid/128;threadIdx.x=tid%128;rho_sequence((W*)states,params,*origin,*g,threads);}
}
extern "C" void host_bsgs_multiply(const W *g,const u64 *scalars,W *output,const Params *params,u32 count) {
    for(u32 i=0;i<count;++i)output[i]=bscale(*g,scalars[i],*params);
}
extern "C" void host_bsgs_seed(u32 *states,const Params *params,const W *g,u64 stride,u32 threads,u32 baby) {
    blockDim.x=128;
    for(u32 tid=0;tid<threads;++tid){blockIdx.x=tid/128;threadIdx.x=tid%128;bsgs_seed((W*)states,params,*g,stride,threads,baby);}
}
extern "C" void host_bsgs_build(u32 *states,const Params *params,const W *delta,u64 *keys,u32 *values,u32 mask,u32 babies,u32 threads,u32 *error) {
    blockDim.x=128;
    for(u64 start=0;start<babies;start+=(u64)threads*BATCH*32){
        u64 end=start+(u64)threads*BATCH*32;
        for(u32 tid=0;tid<threads;++tid){blockIdx.x=tid/128;threadIdx.x=tid%128;bsgs_build((W*)states,params,*delta,keys,values,mask,babies,start,end,threads,error);}
    }
}
extern "C" void host_bsgs_search(const u32 *seeds,u32 *states,const Params *params,const W *q,const W *delta,const u64 *keys,const u32 *values,u32 mask,u64 giants,u64 start,u64 end,u32 threads,u32 *answer) {
    blockDim.x=128;
    for(u32 tid=0;tid<threads;++tid){blockIdx.x=tid/128;threadIdx.x=tid%128;bsgs_search((W*)seeds,(W*)states,params,*q,*delta,keys,values,mask,giants,start,end,threads,answer);}
}
extern "C" void host_arithmetic(const U *a,const U *b,U *out,const Params *params,u32 n) {
    for(u32 i=0;i<n;++i) {
        out[4*i]=mul(a[i],b[i],*params); out[4*i+1]=add(a[i],b[i],params->p);
        out[4*i+2]=subp(a[i],b[i],*params); out[4*i+3]=inv(a[i],*params);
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
extern "C" void host_l2_walk(u32 *states,u32 *prefix,const W *table,const Params *params,W *output,
                          u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask) {
    blockDim.x=128;
    for(u32 tid=0;tid<threads;++tid) {
        blockIdx.x=tid/128;threadIdx.x=tid%128;
        l2_walk((W*)states,prefix,table,params,output,count,overflow,capacity,threads,iterations,mask);
    }
}
extern "C" void host_l2_walk_negation_orbit(u32 *states,u32 *prefix,u32 *phases,
    const W *table,const Params *params,W *output,u32 *output_phases,u32 *count,
    u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask) {
    blockDim.x=128;
    for(u32 tid=0;tid<threads;++tid) {
        blockIdx.x=tid/128;threadIdx.x=tid%128;
        l2_walk_negation_orbit((W*)states,prefix,phases,table,params,output,
            output_phases,count,overflow,capacity,threads,iterations,mask,params->one);
    }
}
