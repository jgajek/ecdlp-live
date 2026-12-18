// Exact 96-bit Montgomery arithmetic. Also compiled as ordinary C++ by the
// CPU differential test harness; no CUDA intrinsics in the arithmetic core.
#ifndef __CUDACC__
#define __device__
#define __forceinline__ inline
#endif
typedef unsigned int u32;
typedef unsigned long long u64;
struct U { u32 v[3]; };
struct W { U x,y,a,b; };
struct Params { U p,n,one,curve_a,r2; u32 n0; };
__device__ __forceinline__ U zero() { return U{{0,0,0}}; }
__device__ __forceinline__ bool eq(U a,U b) {
    return a.v[0]==b.v[0] && a.v[1]==b.v[1] && a.v[2]==b.v[2];
}
__device__ __forceinline__ bool ge(U a,U b) {
    for(int i=2;i>=0;--i) if(a.v[i]!=b.v[i]) return a.v[i]>b.v[i];
    return true;
}
__device__ __forceinline__ U rawsub(U a,U b) {
    u64 borrow=0;
    for(int i=0;i<3;++i) { u64 t=(u64)b.v[i]+borrow; u32 x=a.v[i]; a.v[i]=x-(u32)t; borrow=((u64)x<t); }
    return a;
}
__device__ __forceinline__ U add(U a,U b,U m) {
    U r; u64 c=0;
    for(int i=0;i<3;++i) { c+=(u64)a.v[i]+b.v[i]; r.v[i]=(u32)c; c>>=32; }
    return c || ge(r,m) ? rawsub(r,m) : r;
}
__device__ __forceinline__ U sub(U a,U b,U m) {
    return ge(a,b) ? rawsub(a,b) : rawsub(m,rawsub(b,a));
}
__device__ __forceinline__ U mul_legacy(U a,U b,const Params &c) {
    u32 t[7]={0,0,0,0,0,0,0};
    // Schoolbook product; each sum is bounded by 2^64-1.
    for(int i=0;i<3;++i) {
        u64 carry=0;
        for(int j=0;j<3;++j) { u64 z=(u64)a.v[i]*b.v[j]+t[i+j]+carry; t[i+j]=(u32)z; carry=z>>32; }
        for(int k=i+3;k<7;++k) { u64 z=(u64)t[k]+carry; t[k]=(u32)z; carry=z>>32; }
    }
    for(int i=0;i<3;++i) {
        u32 q=t[i]*c.n0; u64 carry=0;
        for(int j=0;j<3;++j) { u64 z=(u64)q*c.p.v[j]+t[i+j]+carry; t[i+j]=(u32)z; carry=z>>32; }
        for(int k=i+3;k<7;++k) { u64 z=(u64)t[k]+carry; t[k]=(u32)z; carry=z>>32; }
    }
    U r={{t[3],t[4],t[5]}};
    return t[6] || ge(r,c.p) ? rawsub(r,c.p) : r;
}
__device__ __forceinline__ U mul(U a,U b,const Params &c) {
    // Coarsely integrated operand scanning keeps a four-word accumulator
    // plus one carry word. Each outer iteration multiplies one limb and
    // immediately cancels the low
    // word modulo 2^32, instead of materializing a six-word product first.
    u32 t[5]={0,0,0,0,0};
    for(int i=0;i<3;++i) {
        u64 carry=0;
        for(int j=0;j<3;++j) {
            u64 z=(u64)a.v[j]*b.v[i]+t[j]+carry;
            t[j]=(u32)z;carry=z>>32;
        }
        u64 z=(u64)t[3]+carry;
        t[3]=(u32)z;t[4]=(u32)(z>>32);
        u32 q=t[0]*c.n0;
        carry=0;
        for(int j=0;j<3;++j) {
            z=(u64)q*c.p.v[j]+t[j]+carry;
            t[j]=(u32)z;carry=z>>32;
        }
        z=(u64)t[3]+carry;
        t[3]=(u32)z;t[4]+=(u32)(z>>32);
        t[0]=t[1];t[1]=t[2];t[2]=t[3];t[3]=t[4];t[4]=0;
    }
    U r={{t[0],t[1],t[2]}};
    return t[3] || ge(r,c.p) ? rawsub(r,c.p) : r;
}
__device__ __forceinline__ U shift(U a,u32 top=0) {
    for(int i=2;i>=0;--i) {u32 next=a.v[i]&1;a.v[i]=(a.v[i]>>1)|(top<<31);top=next;}return a;
}
__device__ __forceinline__ U half_mod(U a,U p) {
    if(!(a.v[0]&1)) return shift(a);
    U r;u64 carry=0;
    for(int i=0;i<3;++i){carry+=(u64)a.v[i]+p.v[i];r.v[i]=(u32)carry;carry>>=32;}
    return shift(r,(u32)carry);
}
__device__ U inv(U a,const Params &c) {
    if(eq(a,zero()))return zero();
    U b=c.p,x=c.r2,y=zero(),one={{1,0,0}};
    // Binary extended GCD, initialized with R²: if a is a Montgomery value
    // A*R, the result is R²/(A*R)=A^-1*R, already in Montgomery form.
    while(!eq(a,one) && !eq(b,one)) {
        if(eq(a,zero()) || eq(b,zero())) return zero();
        while(!(a.v[0]&1)){a=shift(a);x=half_mod(x,c.p);}
        while(!(b.v[0]&1)){b=shift(b);y=half_mod(y,c.p);}
        if(ge(a,b)){a=rawsub(a,b);x=sub(x,y,c.p);}
        else {b=rawsub(b,a);y=sub(y,x,c.p);}
    }
    return eq(a,one)?x:y;
}
__device__ bool inf(W w) { return eq(w.x,zero()) && eq(w.y,zero()); }
__device__ W pointadd(W w,W t,const Params &c) {
    U aa=add(w.a,t.a,c.n), bb=add(w.b,t.b,c.n);
    if(inf(w)) { t.a=aa;t.b=bb;return t; }
    if(inf(t)) { w.a=aa;w.b=bb;return w; }
    U num,den;
    if(eq(w.x,t.x)) {
        if(eq(add(w.y,t.y,c.p),zero())) return W{zero(),zero(),aa,bb};
        U xx=mul(w.x,w.x,c);
        num=add(add(xx,xx,c.p),xx,c.p); num=add(num,c.curve_a,c.p);
        den=add(w.y,w.y,c.p);
    } else { num=sub(t.y,w.y,c.p);den=sub(t.x,w.x,c.p); }
    U s=mul(num,inv(den,c),c);
    U x=sub(sub(mul(s,s,c),w.x,c.p),t.x,c.p);
    return W{x,sub(mul(s,sub(w.x,x,c.p),c),w.y,c.p),aa,bb};
}
__device__ u32 branch(W w) {
    u64 x=(u64)w.x.v[0]|((u64)w.x.v[1]<<32);
    u64 y=(u64)w.y.v[0]|((u64)w.y.v[1]<<32);
    return (u32)(((x^((u64)w.x.v[2]<<17)^((y<<31)|(y>>33)))*0x9e3779b97f4a7c15ULL)>>58);
}
const int BATCH=8;
// One inverse for eight independent walks per CUDA thread. Exceptional
// denominators use complete affine handling, including the identity.
struct LocalWalks {
    W *w;
    __device__ __forceinline__ W get(int i) const {return w[i];}
    __device__ __forceinline__ void set(int i,W v) const {w[i]=v;}
};
struct CoalescedWalks {
    // Keep the eight complete states in coalesced device storage rather than
    // making every thread retain a 384-byte local W[8] across iterations.
    u32 *data,tid,threads;
    __device__ __forceinline__ W get(int i) const {
        W w;U *f[4]={&w.x,&w.y,&w.a,&w.b};
        for(int k=0;k<4;++k)for(int j=0;j<3;++j)f[k]->v[j]=data[(i*12+k*3+j)*threads+tid];return w;
    }
    __device__ __forceinline__ void set(int i,W w) const {
        const U *f[4]={&w.x,&w.y,&w.a,&w.b};
        for(int k=0;k<4;++k)for(int j=0;j<3;++j)data[(i*12+k*3+j)*threads+tid]=f[k]->v[j];
    }
};
template<class Walks>
__device__ void batch_walks(Walks states,const W *table,const Params &c) {
    U prefix[BATCH],diff[BATCH]; u32 index[BATCH]; U product=c.one;
    for(int i=0;i<BATCH;++i) {
        W w=states.get(i); index[i]=branch(w); W t=table[index[i]];
        diff[i]=sub(t.x,w.x,c.p);
        if(!eq(diff[i],zero()) && !inf(w)) product=mul(product,diff[i],c);
        prefix[i]=product;
    }
    U inverse=inv(product,c);
    for(int i=BATCH-1;i>=0;--i) {
        W w=states.get(i); W t=table[index[i]];
        if(eq(diff[i],zero()) || inf(w)) { states.set(i,pointadd(w,t,c)); continue; }
        U d=mul(inverse,i ? prefix[i-1]:c.one,c); inverse=mul(inverse,diff[i],c);
        U s=mul(sub(t.y,w.y,c.p),d,c);
        U x=sub(sub(mul(s,s,c),w.x,c.p),t.x,c.p);
        states.set(i,W{x,sub(mul(s,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)});
    }
}
__device__ void batch(W *w,const W *table,const Params &c){batch_walks(LocalWalks{w},table,c);}
#ifdef __CUDACC__
extern "C" __global__ void walk(W *states,const W *table,const Params *params,
                                W *output,u32 *count,u32 *overflow,u32 capacity,
                                u32 threads,u32 iterations,u32 mask) {
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;
    if(tid>=threads) return;
    CoalescedWalks walks={(u32*)states,tid,threads};
    for(u32 step=0;step<iterations;++step) {
        batch_walks(walks,table,*params);
        for(int i=0;i<BATCH;++i) {
            W w=walks.get(i);
            if(!inf(w) && (w.x.v[0]&mask)==0) {
                u32 slot=atomicAdd(count,1u);
                if(slot<capacity) output[slot]=w; else atomicExch(overflow,1u);
            }
        }
    }
}
// Hardware differential test: arithmetic and complete batch outputs.
extern "C" __global__ void arithmetic(const U *a,const U *b,U *out,const Params *params,u32 n) {
    u32 i=blockIdx.x*blockDim.x+threadIdx.x; if(i>=n) return;
    Params c=*params; out[4*i]=mul(a[i],b[i],c); out[4*i+1]=add(a[i],b[i],c.p);
    out[4*i+2]=sub(a[i],b[i],c.p); out[4*i+3]=inv(a[i],c);
}
extern "C" __global__ void batch_test(W *w,const W *table,const Params *params) {
    if(blockIdx.x==0 && threadIdx.x==0) batch(w,table,*params);
}
#endif
