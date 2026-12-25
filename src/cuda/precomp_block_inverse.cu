// Optional public-table walk variant. Four CUDA lanes share one field
// inversion; all 128 lanes must reach each barrier on every walk step.
// Adapted from the L2 cooperative inversion, inspired by Gunnar Evermann's
// 128-thread pre96 method: github.com/gevermann/ecdlp-live-toolkit.
// Keep this source outside SOURCE_PRECOMP: the public walk and stored rows
// are unchanged, so existing verified partial tables remain reusable.
__device__ __forceinline__ U precomp_block_inverse(U product,const Params &c){
    __shared__ U values[128], inverses[128];
    const u32 lane=threadIdx.x;
    values[lane]=product;
    __syncthreads();
    if(lane<32){
        const u32 i=lane*4;
        U a=values[i],b=values[i+1],d=values[i+2],e=values[i+3];
        U ab=mul(a,b,c),de=mul(d,e,c);
        U whole=inv(mul(ab,de,c),c);
        U ab_inv=mul(whole,de,c),de_inv=mul(whole,ab,c);
        inverses[i]=mul(ab_inv,b,c);
        inverses[i+1]=mul(ab_inv,a,c);
        inverses[i+2]=mul(de_inv,e,c);
        inverses[i+3]=mul(de_inv,d,c);
    }
    __syncthreads();
    U inverse=inverses[lane];
    __syncthreads();
    return inverse;
}
