// Appended to the unchanged mont96 source in a separate CUDA module.
// Jacobian seed formulas: EFD dbl-2007-bl and madd-2004-hmv, with explicit
// identity, doubling and inverse-point handling. Search remains affine/batched.
// https://www.hyperelliptic.org/EFD/g1p/auto-shortw-jacobian.html
struct BJ { U x,y,z; };
__device__ __forceinline__ U b2(U x,const Params &c){return add(x,x,c.p);}
__device__ BJ bdouble(BJ p,const Params &c) {
    if(eq(p.z,zero()) || eq(p.y,zero())) return BJ{zero(),c.one,zero()};
    U xx=mul(p.x,p.x,c), yy=mul(p.y,p.y,c), yyyy=mul(yy,yy,c), zz=mul(p.z,p.z,c);
    U s=b2(sub(sub(mul(add(p.x,yy,c.p),add(p.x,yy,c.p),c),xx,c.p),yyyy,c.p),c);
    U m=add(add(b2(xx,c),xx,c.p),mul(c.curve_a,mul(zz,zz,c),c),c.p);
    U x=sub(mul(m,m,c),b2(s,c),c.p);
    U y=sub(mul(m,sub(s,x,c.p),c),b2(b2(b2(yyyy,c),c),c),c.p);
    U z=sub(sub(mul(add(p.y,p.z,c.p),add(p.y,p.z,c.p),c),yy,c.p),zz,c.p);
    return BJ{x,y,z};
}
__device__ BJ bmixed(BJ p,W q,const Params &c) {
    if(inf(q)) return p;
    if(eq(p.z,zero())) return BJ{q.x,q.y,c.one};
    U z2=mul(p.z,p.z,c), u=mul(q.x,z2,c), s=mul(q.y,mul(p.z,z2,c),c);
    U h=sub(u,p.x,c.p), r=sub(s,p.y,c.p);
    if(eq(h,zero())) return eq(r,zero()) ? bdouble(p,c) : BJ{zero(),c.one,zero()};
    U hh=mul(h,h,c), hhh=mul(h,hh,c), v=mul(p.x,hh,c);
    U x=sub(sub(mul(r,r,c),hhh,c.p),b2(v,c),c.p);
    U y=sub(mul(r,sub(v,x,c.p),c),mul(p.y,hhh,c),c.p);
    return BJ{x,y,mul(p.z,h,c)};
}
__device__ W bscale(W g,u64 scalar,const Params &c) {
    BJ p={zero(),c.one,zero()};
    for(int bit=63;bit>=0;--bit){p=bdouble(p,c);if((scalar>>bit)&1) p=bmixed(p,g,c);}
    if(eq(p.z,zero())) return W{zero(),zero(),zero(),zero()};
    U zi=inv(p.z,c), z2=mul(zi,zi,c);
    return W{mul(p.x,z2,c),mul(p.y,mul(z2,zi,c),c),zero(),zero()};
}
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
__device__ __forceinline__ u64 bkey(W w){return (u64)w.x.v[0]|((u64)w.x.v[1]<<32);}
__device__ __forceinline__ u64 bhash(u64 x){
    x^=x>>30;x*=0xbf58476d1ce4e5b9ULL;x^=x>>27;x*=0x94d049bb133111ebULL;return x^(x>>31);
}
#ifdef __CUDACC__
// Exact legacy initialization: origin+iG, a=origin.a+i mod n, b=origin.b.
// The starting origin is computed once by the independent CPU reference.
extern "C" __global__ void rho_sequence(W *output,const Params *params,W origin,W generator,u32 threads){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks states={(u32*)output,tid,threads};
    for(int i=0;i<BATCH;++i){
        u64 index=(u64)i*threads+tid;
        W offset=bscale(generator,index,*params);
        W value=pointadd(origin,offset,*params);
        value.a=add(origin.a,U{{(u32)index,0,0}},params->n);
        value.b=origin.b;
        states.set(i,value);
    }
}
extern "C" __global__ void bsgs_clear(u64 *keys,u32 capacity){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;
    if(tid<capacity)keys[tid]=~0ULL;
}
extern "C" __global__ void bsgs_seed(W *output,const Params *params,W g,u64 stride,u32 threads,u32 baby){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks states={(u32*)output,tid,threads};
    u64 n=(u64)params->n.v[0]|((u64)params->n.v[1]<<32);
    for(int i=0;i<BATCH;++i){
        u64 index=(u64)i*threads+tid;
        u64 k=baby ? index+1 : (n-(index*stride)%n)%n;
        states.set(i,bscale(g,k,*params));
    }
}
extern "C" __global__ void bsgs_build(W *states,const Params *params,W delta,u64 *keys,u32 *values,
    u32 mask,u32 babies,u64 start,u64 end,u32 threads,u32 *error){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks points={(u32*)states,tid,threads};
    u64 batch=(u64)threads*BATCH;
    for(u64 base=start;base<end && base<babies;base+=batch){
        for(int i=0;i<BATCH;++i){
            u64 j=base+(u64)i*threads+tid+1;if(j>babies)continue;
            W w=points.get(i);if(inf(w)){atomicExch(error,1u);continue;}
            u64 key=bkey(w);u32 slot=(u32)bhash(key)&mask;bool inserted=false;
            for(u32 probe=0;probe<4096;++probe){
                u64 old=atomicCAS(keys+slot,~0ULL,key);
                if(old==~0ULL){values[slot]=(u32)j;inserted=true;break;}
                if(old==key){atomicExch(error,2u);break;}
                slot=(slot+1)&mask;
            }
            if(!inserted)atomicExch(error,3u);
        }
        if(base+batch<babies)bconstant(points,delta,*params);
    }
}
// answer = claimed, giant index, baby index, error. Kernels finish before host reads.
extern "C" __global__ void bsgs_search(const W *seeds,W *states,const Params *params,W q,W delta,
    const u64 *keys,const u32 *values,u32 mask,u64 giants,u64 start,u64 end,u32 threads,u32 *answer){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks fixed={(u32*)seeds,tid,threads}, points={(u32*)states,tid,threads};
    if(start==0){for(int i=0;i<BATCH;++i)points.set(i,fixed.get(i));bconstant(points,q,*params);}
    u64 batch=(u64)threads*BATCH;
    for(u64 base=start;base<end && base<giants;base+=batch){
        for(int i=0;i<BATCH;++i){
            u64 index=base+(u64)i*threads+tid;if(index>=giants)continue;
            W w=points.get(i);bool found=inf(w);u32 j=0;
            if(!found){
                u64 key=bkey(w);u32 slot=(u32)bhash(key)&mask;bool stopped=false;
                for(u32 probe=0;probe<4096;++probe){
                    u64 old=keys[slot];if(old==~0ULL){stopped=true;break;}
                    if(old==key){j=values[slot];found=true;stopped=true;break;}
                    slot=(slot+1)&mask;
                }
                if(!stopped)atomicExch(answer+3,1u);
            }
            if(found && atomicCAS(answer,0u,1u)==0u){answer[1]=(u32)index;answer[2]=j;}
        }
        if(base+batch<giants)bconstant(points,delta,*params);
    }
}
#endif
