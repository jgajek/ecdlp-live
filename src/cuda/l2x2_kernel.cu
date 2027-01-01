// Two interleaved L2 walk batches per CUDA thread ("x2", opt4).
//
// The SoA state layout, prefix scratch, phase tags, table, outputs and launch
// arguments are exactly those of l2_walk / l2_walk_negation_orbit: "threads"
// is still the number of logical walk columns (8 walks each). A grid of
// ceil(threads/2) CUDA threads is launched; CUDA thread c owns columns c and
// c+ceil(threads/2). Each step of each walk is the same affine addition as in
// the one-walk kernels, so states, phase tags and the DP record multiset are
// bit-identical (only the order of records in the output buffer may differ,
// which was already nondeterministic across threads).
//
// ILP: the two Montgomery product chains of the forward pass are independent,
// and the backward pass advances slot i of both columns in one straight-line
// block (no branch on the common path), so ptxas can overlap the two carry
// chains. Exceptional slots (identity, equal x) drop to the complete serial
// path for that slot only.
// Shared inversion (default): one binary-GCD inversion of P_A*P_B per pair of
// batches, split as inv*P_B and inv*P_A (3 extra multiplies, one GCD fewer).
// Register shaping: coordinates and coefficients are loaded from the coalesced
// SoA only where consumed; the pre-step point needed by the negation escape is
// reloaded from memory (the state is not yet overwritten) instead of being
// kept live; outer loops are not unrolled.
__device__ __forceinline__ U x2_ld(const u32 *s,u32 col,u32 threads,int i,int k){
    U v;for(int j=0;j<3;++j)v.v[j]=s[(i*12+k*3+j)*threads+col];return v;
}
__device__ __forceinline__ W x2_get(const u32 *s,u32 col,u32 threads,int i){
    return W{x2_ld(s,col,threads,i,0),x2_ld(s,col,threads,i,1),x2_ld(s,col,threads,i,2),x2_ld(s,col,threads,i,3)};
}
__device__ __forceinline__ void x2_set(u32 *s,u32 col,u32 threads,int i,W w){
    const U *f[4]={&w.x,&w.y,&w.a,&w.b};
    for(int k=0;k<4;++k)for(int j=0;j<3;++j)s[(i*12+k*3+j)*threads+col]=f[k]->v[j];
}
__device__ __forceinline__ bool x2_inf(U x,U y){return eq(x,zero())&&eq(y,zero());}
// Complete serial step for one slot (identical to the one-walk kernels).
__device__ __forceinline__ W x2_general(const u32 *s,const u32 *prefix,u32 col,u32 threads,int i,
    const W *table,u32 idx,U &inverse,const Params &c){
    W w=x2_get(s,col,threads,i),t=table[idx];
    U diff=sub(t.x,w.x,c.p);
    if(inf(w)||inf(t)||eq(diff,zero()))return pointadd(w,t,c);
    U d=mul(inverse,i?l2_prefix_get((u32*)prefix,col,threads,i-1):c.one,c);
    inverse=mul(inverse,diff,c);
    U slope=mul(sub(t.y,w.y,c.p),d,c);
    U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
    return W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)};
}
// Canonicalize/escape (negation), store, and emit a DP for one finished slot.
template<bool NEG>
__device__ __forceinline__ void x2_finish(u32 *s,u32 *phases,u32 col,u32 threads,int i,u32 tag,
    u32 idx,W w,const Params &c,W *output,u32 *output_phases,u32 *count,u32 *overflow,
    u32 capacity,u32 mask){
    u32 phase=0;
    if(NEG){
        u32 old_phase=tag&1u;
        phase=negation_canonical(w,old_phase,c);
        u32 hash=cubic_fingerprint(w.x);
        // idx = phase*64 + branch(old), so idx&63 is branch(old).
        bool escape=!inf(w)&&(branch(w)==(idx&63u)||hash==(tag>>8));
        if(escape){
            W old=x2_get(s,col,threads,i);
            w=pointadd(old,old,c);
            phase=negation_canonical(w,old_phase,c);
            tag=cubic_tag(w,phase);
        }else{
            u32 age=(tag>>3)&31u;
            if(age==31u)tag=(hash<<8)|phase;
            else tag=(tag&0xffffff00u)|((age+1u)<<3)|phase;
        }
        phases[i*threads+col]=tag;
    }
    x2_set(s,col,threads,i,w);
    if(!inf(w)&&(w.x.v[0]&mask)==0){
        u32 slot=atomicAdd(count,1u);
        if(slot<capacity){output[slot]=w;if(NEG)output_phases[slot]=phase;}
        else atomicExch(overflow,1u);
    }
}
#ifdef __CUDACC__
template<bool NEG,bool SHARED_INV>
__device__ __forceinline__ void l2x2_body(u32 *s,u32 *prefix,u32 *phases,const W *__restrict__ table,
    const Params *params,W *output,u32 *output_phases,u32 *count,u32 *overflow,
    u32 capacity,u32 threads,u32 iterations,u32 mask){
    const u32 half=(threads+1u)>>1;
    const u32 ca=blockIdx.x*blockDim.x+threadIdx.x;if(ca>=half)return;
    const bool hasB=ca+half<threads;
    const u32 cb=hasB?ca+half:ca; // without B, B aliases A but never writes
    const Params c=*params;
    #ifdef __CUDA_ARCH__
    #pragma unroll 1
    #endif
    for(u32 step=0;step<iterations;++step){
        U pa=c.one,pb=c.one;
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=0;i<BATCH;++i){
            U xa=x2_ld(s,ca,threads,i,0),ya=x2_ld(s,ca,threads,i,1);
            U xb=x2_ld(s,cb,threads,i,0),yb=x2_ld(s,cb,threads,i,1);
            W wa{xa,ya,zero(),zero()},wb{xb,yb,zero(),zero()};
            u32 ia=branch(wa),ib=branch(wb);
            if(NEG){ia+=(phases[i*threads+ca]&1u)*64u;ib+=(phases[i*threads+cb]&1u)*64u;}
            U txa=table[ia].x,tya=table[ia].y,txb=table[ib].x,tyb=table[ib].y;
            U da=sub(txa,xa,c.p),db=sub(txb,xb,c.p);
            U ma=mul(pa,da,c),mb=mul(pb,db,c);
            if(!x2_inf(xa,ya)&&!x2_inf(txa,tya)&&!eq(da,zero()))pa=ma;
            if(hasB&&!x2_inf(xb,yb)&&!x2_inf(txb,tyb)&&!eq(db,zero()))pb=mb;
            l2_prefix_set(prefix,ca,threads,i,pa);
            if(hasB)l2_prefix_set(prefix,cb,threads,i,pb);
        }
        U inva,invb;
        if(SHARED_INV){
            U inverse=inv(mul(pa,pb,c),c);
            inva=mul(inverse,pb,c);invb=mul(inverse,pa,c);
        }else{
            inva=inv(pa,c);invb=hasB?inv(pb,c):c.one;
        }
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=BATCH-1;i>=0;--i){
            u32 taga=NEG?phases[i*threads+ca]:0u,tagb=NEG?phases[i*threads+cb]:0u;
            U xa=x2_ld(s,ca,threads,i,0),ya=x2_ld(s,ca,threads,i,1);
            U xb=x2_ld(s,cb,threads,i,0),yb=x2_ld(s,cb,threads,i,1);
            u32 ia=branch(W{xa,ya,zero(),zero()}),ib=branch(W{xb,yb,zero(),zero()});
            if(NEG){ia+=(taga&1u)*64u;ib+=(tagb&1u)*64u;}
            U txa=table[ia].x,tya=table[ia].y,txb=table[ib].x,tyb=table[ib].y;
            U da=sub(txa,xa,c.p),db=sub(txb,xb,c.p);
            bool fa=!x2_inf(xa,ya)&&!x2_inf(txa,tya)&&!eq(da,zero());
            bool fb=hasB&&!x2_inf(xb,yb)&&!x2_inf(txb,tyb)&&!eq(db,zero());
            W wa,wb;
            if(fa&&fb){
                // Common path: both slots in one branch-free block.
                U pva=i?l2_prefix_get(prefix,ca,threads,i-1):c.one;
                U pvb=i?l2_prefix_get(prefix,cb,threads,i-1):c.one;
                U dia=mul(inva,pva,c),dib=mul(invb,pvb,c);
                inva=mul(inva,da,c);invb=mul(invb,db,c);
                U sa=mul(sub(tya,ya,c.p),dia,c),sb=mul(sub(tyb,yb,c.p),dib,c);
                U nxa=sub(sub(mul(sa,sa,c),xa,c.p),txa,c.p),nxb=sub(sub(mul(sb,sb,c),xb,c.p),txb,c.p);
                U nya=sub(mul(sa,sub(xa,nxa,c.p),c),ya,c.p),nyb=sub(mul(sb,sub(xb,nxb,c.p),c),yb,c.p);
                wa=W{nxa,nya,add(x2_ld(s,ca,threads,i,2),table[ia].a,c.n),add(x2_ld(s,ca,threads,i,3),table[ia].b,c.n)};
                wb=W{nxb,nyb,add(x2_ld(s,cb,threads,i,2),table[ib].a,c.n),add(x2_ld(s,cb,threads,i,3),table[ib].b,c.n)};
            }else{
                wa=x2_general(s,prefix,ca,threads,i,table,ia,inva,c);
                wb=hasB?x2_general(s,prefix,cb,threads,i,table,ib,invb,c):wa;
            }
            x2_finish<NEG>(s,phases,ca,threads,i,taga,ia,wa,c,output,output_phases,count,overflow,capacity,mask);
            if(hasB)x2_finish<NEG>(s,phases,cb,threads,i,tagb,ib,wb,c,output,output_phases,count,overflow,capacity,mask);
        }
    }
}
#define L2X2_KERNELS(SUFFIX,ATTR,SHARED) \
extern "C" __global__ void ATTR l2_walk_x2##SUFFIX(W *states,u32 *prefix,const W *__restrict__ table, \
    const Params *params,W *output,u32 *count,u32 *overflow,u32 capacity,u32 threads,u32 iterations,u32 mask){ \
    l2x2_body<false,SHARED>((u32*)states,prefix,(u32*)0,table,params,output,(u32*)0,count,overflow,capacity,threads,iterations,mask); \
} \
extern "C" __global__ void ATTR l2_walk_negation_orbit_x2##SUFFIX(W *states,u32 *prefix,u32 *phases, \
    const W *__restrict__ table,const Params *params,W *output,u32 *output_phases,u32 *count,u32 *overflow, \
    u32 capacity,u32 threads,u32 iterations,u32 mask,U unused_beta){ \
    (void)unused_beta; \
    l2x2_body<true,SHARED>((u32*)states,prefix,phases,table,params,output,output_phases,count,overflow,capacity,threads,iterations,mask); \
}
#define L2X2_NOATTR
L2X2_KERNELS(,L2X2_NOATTR,true)
L2X2_KERNELS(_r96,__maxnreg__(96),true)
L2X2_KERNELS(_r128,__maxnreg__(128),true)
L2X2_KERNELS(_r160,__maxnreg__(160),true)
L2X2_KERNELS(_noshare,L2X2_NOATTR,false)
#endif

