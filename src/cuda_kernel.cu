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
__device__ __forceinline__ U add_ref(U a,U b,U m) {
    U r; u64 c=0;
    for(int i=0;i<3;++i) { c+=(u64)a.v[i]+b.v[i]; r.v[i]=(u32)c; c>>=32; }
    return c || ge(r,m) ? rawsub(r,m) : r;
}
__device__ __forceinline__ U sub_ref(U a,U b,U m) {
    return ge(a,b) ? rawsub(a,b) : rawsub(m,rawsub(b,a));
}
#if defined(__CUDA_ARCH__) && !defined(MONT96_PORTABLE)
// Branch-free PTX add/sub (device only). Both are bit-identical to the
// reference for every input, not just reduced ones:
// add: r=a+b (carry k); s=r-m (borrow w); keep r only if k-w underflows.
// sub: d=a-b; mask=0-borrow; d+(m&mask) == m-(b-a) mod 2^96 when a<b.
__device__ __forceinline__ U add(U a,U b,U m) {
    U r;
    asm("{\n\t.reg .u32 r0,r1,r2,k,s0,s1,s2,w,z;\n\t.reg .pred ok;\n\tmov.u32 z,0;\n\t"
        "add.cc.u32  r0, %3, %6;\n\t"
        "addc.cc.u32 r1, %4, %7;\n\t"
        "addc.cc.u32 r2, %5, %8;\n\t"
        "addc.u32    k, z, z;\n\t"
        "sub.cc.u32  s0, r0, %9;\n\t"
        "subc.cc.u32 s1, r1, %10;\n\t"
        "subc.cc.u32 s2, r2, %11;\n\t"
        "subc.u32    w, k, z;\n\t"
        "setp.ne.u32 ok, w, 0xffffffff;\n\t"
        "selp.u32 %0, s0, r0, ok;\n\t"
        "selp.u32 %1, s1, r1, ok;\n\t"
        "selp.u32 %2, s2, r2, ok;\n\t}"
        : "=r"(r.v[0]),"=r"(r.v[1]),"=r"(r.v[2])
        : "r"(a.v[0]),"r"(a.v[1]),"r"(a.v[2]),"r"(b.v[0]),"r"(b.v[1]),"r"(b.v[2]),
          "r"(m.v[0]),"r"(m.v[1]),"r"(m.v[2]));
    return r;
}
__device__ __forceinline__ U sub(U a,U b,U m) {
    U r;
    asm("{\n\t.reg .u32 mk,m0,m1,m2,z;\n\tmov.u32 z,0;\n\t"
        "sub.cc.u32  %0, %3, %6;\n\t"
        "subc.cc.u32 %1, %4, %7;\n\t"
        "subc.cc.u32 %2, %5, %8;\n\t"
        "subc.u32    mk, z, z;\n\t"
        "and.b32 m0, %9, mk;\n\t"
        "and.b32 m1, %10, mk;\n\t"
        "and.b32 m2, %11, mk;\n\t"
        "add.cc.u32  %0, %0, m0;\n\t"
        "addc.cc.u32 %1, %1, m1;\n\t"
        "addc.u32    %2, %2, m2;\n\t}"
        : "=&r"(r.v[0]),"=&r"(r.v[1]),"=&r"(r.v[2])
        : "r"(a.v[0]),"r"(a.v[1]),"r"(a.v[2]),"r"(b.v[0]),"r"(b.v[1]),"r"(b.v[2]),
          "r"(m.v[0]),"r"(m.v[1]),"r"(m.v[2]));
    return r;
}
#else
__device__ __forceinline__ U add(U a,U b,U m) { return add_ref(a,b,m); }
__device__ __forceinline__ U sub(U a,U b,U m) { return sub_ref(a,b,m); }
#endif
__device__ __forceinline__ U subp(U a,U b,const Params &c) {
#ifdef ECDLP96_SPECIAL
    // For p=2^96-17, the wrapped difference is at least 18 when a<b.
    // Correct its wrap by subtracting 17, avoiding a comparison and a
    // second full-width subtraction on the common field-subtraction path.
    U r; u64 borrow=0;
    for(int i=0;i<3;++i) {
        u64 t=(u64)b.v[i]+borrow;
        u32 x=a.v[i];
        r.v[i]=x-(u32)t;
        borrow=((u64)x<t);
    }
    return borrow ? rawsub(r,U{{17,0,0}}) : r;
#else
    return sub(a,b,c.p);
#endif
}
__device__ __forceinline__ U mul_ref(U a,U b,const Params &c) {
    // Reference Montgomery multiply (the original portable kernel). Kept
    // verbatim: it is the oracle for the differential tests of mul()/sqr().
    u32 t[7]={0,0,0,0,0,0,0};
    // Schoolbook product; each sum is bounded by 2^64-1.
    for(int i=0;i<3;++i) {
        u64 carry=0;
        for(int j=0;j<3;++j) { u64 z=(u64)a.v[i]*b.v[j]+t[i+j]+carry; t[i+j]=(u32)z; carry=z>>32; }
        for(int k=i+3;k<7;++k) { u64 z=(u64)t[k]+carry; t[k]=(u32)z; carry=z>>32; }
    }
    for(int i=0;i<3;++i) {
        u32 q=t[i]*c.n0; u64 carry=0;
        for(int j=0;j<3;++j) {
#ifdef ECDLP96_SPECIAL
            // For p=2^96-17, p's limbs are (2^32-17, 2^32-1, 2^32-1).
            // Replace each wide q*p limb product with a shift and subtraction.
            u64 qp=((u64)q<<32)-(j==0 ? (u64)q*17u : (u64)q);
#else
            u64 qp=(u64)q*c.p.v[j];
#endif
            u64 z=qp+t[i+j]+carry; t[i+j]=(u32)z; carry=z>>32;
        }
        for(int k=i+3;k<7;++k) { u64 z=(u64)t[k]+carry; t[k]=(u32)z; carry=z>>32; }
    }
    U r={{t[3],t[4],t[5]}};
    return t[6] || ge(r,c.p) ? rawsub(r,c.p) : r;
}
// Squaring entry point for the differential harness (plain multiply until the
// dedicated squaring commit).
__device__ __forceinline__ U sqr_portable(U a,const Params &c) { return mul_ref(a,a,c); }
#if defined(__CUDA_ARCH__) && !defined(MONT96_PORTABLE)
// PTX carry-chain Montgomery arithmetic (device only). Operand layout shared
// by mul and sqr: %0-%2 result, %3-%5 p, %6 n0, %7-%9 a, %10-%12 b.
// The product is formed in t0..t5 with even/odd mad.lo/madc.hi chains; each
// reduction row adds q*p (q=t_i*n0) so t_i becomes 0; t6 holds the final
// carry (sum < 2^192+2^96*p < 2^193). The final subtract is branch-free:
// s=t-p, keep t only if the 97-bit difference borrowed.
#define MONT96_REDC_ROW(I,I1,I2,I3,PROP1,PROP2) \
    "mul.lo.u32 q, t" #I ", %6;\n\t" \
    "mad.lo.cc.u32  t" #I  ", q, %3, t" #I  ";\n\t" \
    "madc.hi.cc.u32 t" #I1 ", q, %3, t" #I1 ";\n\t" \
    "madc.lo.cc.u32 t" #I2 ", q, %5, t" #I2 ";\n\t" \
    "madc.hi.cc.u32 t" #I3 ", q, %5, t" #I3 ";\n\t" PROP1 \
    "mad.lo.cc.u32  t" #I1 ", q, %4, t" #I1 ";\n\t" \
    "madc.hi.cc.u32 t" #I2 ", q, %4, t" #I2 ";\n\t" PROP2
#define MONT96_REDC_FINAL \
    MONT96_REDC_ROW(0,1,2,3, \
        "addc.cc.u32 t4,t4,z;\n\taddc.cc.u32 t5,t5,z;\n\taddc.u32 t6,t6,z;\n\t", \
        "addc.cc.u32 t3,t3,z;\n\taddc.cc.u32 t4,t4,z;\n\taddc.cc.u32 t5,t5,z;\n\taddc.u32 t6,t6,z;\n\t") \
    MONT96_REDC_ROW(1,2,3,4, \
        "addc.cc.u32 t5,t5,z;\n\taddc.u32 t6,t6,z;\n\t", \
        "addc.cc.u32 t4,t4,z;\n\taddc.cc.u32 t5,t5,z;\n\taddc.u32 t6,t6,z;\n\t") \
    MONT96_REDC_ROW(2,3,4,5, \
        "addc.u32 t6,t6,z;\n\t", \
        "addc.cc.u32 t5,t5,z;\n\taddc.u32 t6,t6,z;\n\t") \
    "sub.cc.u32  s0, t3, %3;\n\t" \
    "subc.cc.u32 s1, t4, %4;\n\t" \
    "subc.cc.u32 s2, t5, %5;\n\t" \
    "subc.u32    bw, t6, z;\n\t" \
    "setp.ne.u32 ok, bw, 0xffffffff;\n\t" \
    "selp.u32 %0, s0, t3, ok;\n\t" \
    "selp.u32 %1, s1, t4, ok;\n\t" \
    "selp.u32 %2, s2, t5, ok;\n\t"
#define MONT96_REGS "{\n\t.reg .u32 t0,t1,t2,t3,t4,t5,t6,q,s0,s1,s2,bw,z;\n\t.reg .pred ok;\n\tmov.u32 z,0;\n\tmov.u32 t6,0;\n\t"
__device__ __forceinline__ U mul_ptx(U a,U b,const Params &c) {
    U r;
    asm(MONT96_REGS
        // row a0
        "mul.lo.u32 t0, %7, %10;\n\t"
        "mul.hi.u32 t1, %7, %10;\n\t"
        "mul.lo.u32 t2, %7, %12;\n\t"
        "mul.hi.u32 t3, %7, %12;\n\t"
        "mad.lo.cc.u32  t1, %7, %11, t1;\n\t"
        "madc.hi.cc.u32 t2, %7, %11, t2;\n\t"
        "addc.u32       t3, t3, z;\n\t"
        // row a1
        "mad.lo.cc.u32  t1, %8, %10, t1;\n\t"
        "madc.hi.cc.u32 t2, %8, %10, t2;\n\t"
        "madc.lo.cc.u32 t3, %8, %12, t3;\n\t"
        "madc.hi.u32    t4, %8, %12, z;\n\t"
        "mad.lo.cc.u32  t2, %8, %11, t2;\n\t"
        "madc.hi.cc.u32 t3, %8, %11, t3;\n\t"
        "addc.u32       t4, t4, z;\n\t"
        // row a2
        "mad.lo.cc.u32  t2, %9, %10, t2;\n\t"
        "madc.hi.cc.u32 t3, %9, %10, t3;\n\t"
        "madc.lo.cc.u32 t4, %9, %12, t4;\n\t"
        "madc.hi.u32    t5, %9, %12, z;\n\t"
        "mad.lo.cc.u32  t3, %9, %11, t3;\n\t"
        "madc.hi.cc.u32 t4, %9, %11, t4;\n\t"
        "addc.u32       t5, t5, z;\n\t"
        MONT96_REDC_FINAL
        "}"
        : "=r"(r.v[0]),"=r"(r.v[1]),"=r"(r.v[2])
        : "r"(c.p.v[0]),"r"(c.p.v[1]),"r"(c.p.v[2]),"r"(c.n0),
          "r"(a.v[0]),"r"(a.v[1]),"r"(a.v[2]),"r"(b.v[0]),"r"(b.v[1]),"r"(b.v[2]));
    return r;
}
__device__ __forceinline__ U sqr_ptx(U a,const Params &c) {
    U r;
    asm(MONT96_REGS
        // cross products a0a1, a0a2, a1a2 into t1..t4 (sum < 2^160)
        "mul.lo.u32 t1, %7, %8;\n\t"
        "mul.hi.u32 t2, %7, %8;\n\t"
        "mad.lo.cc.u32 t2, %7, %9, t2;\n\t"
        "madc.hi.u32   t3, %7, %9, z;\n\t"
        "mad.lo.cc.u32 t3, %8, %9, t3;\n\t"
        "madc.hi.u32   t4, %8, %9, z;\n\t"
        // double
        "add.cc.u32  t1, t1, t1;\n\t"
        "addc.cc.u32 t2, t2, t2;\n\t"
        "addc.cc.u32 t3, t3, t3;\n\t"
        "addc.cc.u32 t4, t4, t4;\n\t"
        "addc.u32    t5, z, z;\n\t"
        // diagonal squares
        "mul.lo.u32     t0, %7, %7;\n\t"
        "mad.hi.cc.u32  t1, %7, %7, t1;\n\t"
        "madc.lo.cc.u32 t2, %8, %8, t2;\n\t"
        "madc.hi.cc.u32 t3, %8, %8, t3;\n\t"
        "madc.lo.cc.u32 t4, %9, %9, t4;\n\t"
        "madc.hi.u32    t5, %9, %9, t5;\n\t"
        MONT96_REDC_FINAL
        "}"
        : "=r"(r.v[0]),"=r"(r.v[1]),"=r"(r.v[2])
        : "r"(c.p.v[0]),"r"(c.p.v[1]),"r"(c.p.v[2]),"r"(c.n0),
          "r"(a.v[0]),"r"(a.v[1]),"r"(a.v[2]));
    return r;
}
__device__ __forceinline__ U mul(U a,U b,const Params &c) { return mul_ptx(a,b,c); }
__device__ __forceinline__ U sqr(U a,const Params &c) { return sqr_ptx(a,c); }
#else
__device__ __forceinline__ U mul(U a,U b,const Params &c) { return mul_ref(a,b,c); }
__device__ __forceinline__ U sqr(U a,const Params &c) { return sqr_portable(a,c); }
#endif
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
        if(ge(a,b)){a=rawsub(a,b);x=subp(x,y,c);}
        else {b=rawsub(b,a);y=subp(y,x,c);}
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
    } else { num=subp(t.y,w.y,c);den=subp(t.x,w.x,c); }
    U s=mul(num,inv(den,c),c);
    U x=subp(subp(mul(s,s,c),w.x,c),t.x,c);
    return W{x,subp(mul(s,subp(w.x,x,c),c),w.y,c),aa,bb};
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
        diff[i]=subp(t.x,w.x,c);
        if(!eq(diff[i],zero()) && !inf(w)) product=mul(product,diff[i],c);
        prefix[i]=product;
    }
    U inverse=inv(product,c);
    for(int i=BATCH-1;i>=0;--i) {
        W w=states.get(i); W t=table[index[i]];
        if(eq(diff[i],zero()) || inf(w)) { states.set(i,pointadd(w,t,c)); continue; }
        U d=mul(inverse,i ? prefix[i-1]:c.one,c); inverse=mul(inverse,diff[i],c);
        U s=mul(subp(t.y,w.y,c),d,c);
        U x=subp(subp(mul(s,s,c),w.x,c),t.x,c);
        states.set(i,W{x,subp(mul(s,subp(w.x,x,c),c),w.y,c),add(w.a,t.a,c.n),add(w.b,t.b,c.n)});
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
    out[4*i+2]=subp(a[i],b[i],c); out[4*i+3]=inv(a[i],c);
}
// Differential test: production mul/sqr/add/sub (PTX on device) vs references.
#define MONT_DIFF_STRIDE 12
extern "C" __global__ void mont_diff(const U *a,const U *b,U *out,const Params *params,u32 n) {
    u32 i=blockIdx.x*blockDim.x+threadIdx.x; if(i>=n) return;
    Params c=*params; U x=a[i],y=b[i];
    U *o=out+MONT_DIFF_STRIDE*i;
    o[0]=mul(x,y,c); o[1]=mul_ref(x,y,c); o[2]=sqr(x,c); o[3]=mul_ref(x,x,c);
    o[4]=add(x,y,c.p); o[5]=add_ref(x,y,c.p); o[6]=sub(x,y,c.p); o[7]=sub_ref(x,y,c.p);
    o[8]=add(x,y,c.n); o[9]=add_ref(x,y,c.n); o[10]=sub(x,y,c.n); o[11]=sub_ref(x,y,c.n);
}
extern "C" __global__ void batch_test(W *w,const W *table,const Params *params) {
    if(blockIdx.x==0 && threadIdx.x==0) batch(w,table,*params);
}
#endif
