// Helpers used by both the BSGS/L2 module and fixed-generator preprocessing.
// Changes here can alter the cached public-generator table's walk or keys.
__device__ void bconstant(CoalescedWalks states,W t,const Params &c) {
    U prefix[BATCH], diff[BATCH], product=c.one;
    for(int i=0;i<BATCH;++i){
        W w=states.get(i);diff[i]=sub(t.x,w.x,c.p);
        if(!eq(diff[i],zero()) && !inf(w) && !inf(t))product=mul(product,diff[i],c);
        prefix[i]=product;
    }
    U inverse=inv(product,c);
    for(int i=BATCH-1;i>=0;--i){
        W w=states.get(i);
        if(eq(diff[i],zero()) || inf(w) || inf(t)){states.set(i,pointadd(w,t,c));continue;}
        U d=mul(inverse,i?prefix[i-1]:c.one,c);inverse=mul(inverse,diff[i],c);
        U slope=mul(sub(t.y,w.y,c.p),d,c);
        U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
        states.set(i,W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),zero(),zero()});
    }
}
__device__ __forceinline__ u64 bhash(u64 x){
    x^=x>>30;x*=0xbf58476d1ce4e5b9ULL;x^=x>>27;x*=0x94d049bb133111ebULL;return x^(x>>31);
}
__device__ __forceinline__ void l2_prefix_set(u32 *p,u32 tid,u32 threads,int i,U value){
    for(int j=0;j<3;++j)p[(i*3+j)*threads+tid]=value.v[j];
}
__device__ __forceinline__ U l2_prefix_get(u32 *p,u32 tid,u32 threads,int i){
    U value;for(int j=0;j<3;++j)value.v[j]=p[(i*3+j)*threads+tid];return value;
}
