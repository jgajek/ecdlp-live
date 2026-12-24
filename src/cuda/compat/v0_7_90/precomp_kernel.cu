// Fixed-generator preprocessing. Every jump is a known multiple of G.
// Stored fingerprints are filters only; the host verifies d*G==Q for every hit.
__device__ __forceinline__ u64 precomp_hash(W w){
    u64 x=(u64)w.x.v[0]|((u64)w.x.v[1]<<32);
    u64 y=(u64)w.y.v[0]|((u64)w.y.v[1]<<32);
    u64 high=((u64)w.x.v[2]<<32)|(u64)w.y.v[2];
    return bhash(x^((y<<23)|(y>>41))^((high<<41)|(high>>23)));
}
__device__ __forceinline__ u32 precomp_fingerprint(u64 hash){
    u32 key=(u32)(hash>>32);return key==~0u?~1u:key;
}
// SS-68 has a sub-64-bit scalar. Its table keeps the full fingerprint and
// only two scalar limbs, reducing each half-full slot from 16 to 12 bytes.
__device__ void precomp_accept(W w,const Params &c,u32 *keys,u32 *values,u32 mask,u32 value_words,
    u32 *count,u32 goal,u32 *error,u32 *answer,bool build){
    if(ge(w.a,c.n)){atomicExch(error,2u);return;}
    u64 hash=precomp_hash(w);U a=w.a;
    if(value_words==2 && a.v[2]!=0u){atomicExch(error,3u);return;}
    u32 key=precomp_fingerprint(hash),slot=(u32)hash&mask;
    if(build && atomicAdd(count,1u)>=goal)return;
    for(u32 probe=0;probe<4096;++probe){
        if(build){
            // Equal fingerprints remain separate entries. Values publish before
            // the stream is synchronized and before any online lookup starts.
            if(atomicCAS(keys+slot,~0u,key)==~0u){
                u32 *row=values+(u64)slot*value_words;
                row[0]=a.v[0];row[1]=a.v[1];if(value_words==3)row[2]=a.v[2];
                return;
            }
        }else{
            u32 old=keys[slot];if(old==~0u)return;
            if(old==key && atomicCAS(count,0u,1u)==0u){
                const u32 *row=values+(u64)slot*value_words;
                U pre={{row[0],row[1],value_words==2?0u:row[2]}};
                for(int i=0;i<3;++i){answer[i]=pre.v[i];answer[3+i]=a.v[i];}
                answer[6]=(u32)hash;answer[7]=(u32)(hash>>32);answer[8]=slot;return;
            }
        }
        slot=(slot+1)&mask;
    }
    atomicExch(error,1u);
}
__device__ __forceinline__ void precomp_walk_body(W *states,u32 *prefix,const W *table,const Params *params,
    u32 *keys,u32 *values,u32 mask,u32 value_words,u32 *count,u32 goal,u32 *error,u32 *answer,
    u32 threads,u32 iterations,u32 dp_mask,bool build){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks walks={(u32*)states,tid,threads};const Params c=*params;
    for(u32 step=0;step<iterations;++step){
        U product=c.one;
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=0;i<BATCH;++i){
            W w=walks.get(i),t=table[branch(w)];U diff=sub(t.x,w.x,c.p);
            if(!inf(w)&&!inf(t)&&!eq(diff,zero()))product=mul(product,diff,c);
            l2_prefix_set(prefix,tid,threads,i,product);
        }
        U inverse=inv(product,c);
        #ifdef __CUDA_ARCH__
        #pragma unroll 1
        #endif
        for(int i=BATCH-1;i>=0;--i){
            W w=walks.get(i),t=table[branch(w)];U diff=sub(t.x,w.x,c.p);
            if(inf(w)||inf(t)||eq(diff,zero()))w=pointadd(w,t,c);
            else{
                U den=mul(inverse,i?l2_prefix_get(prefix,tid,threads,i-1):c.one,c);
                inverse=mul(inverse,diff,c);
                U slope=mul(sub(t.y,w.y,c.p),den,c);
                U x=sub(sub(mul(slope,slope,c),w.x,c.p),t.x,c.p);
                w=W{x,sub(mul(slope,sub(w.x,x,c.p),c),w.y,c.p),add(w.a,t.a,c.n),add(w.b,t.b,c.n)};
            }
            walks.set(i,w);
            if(!inf(w)&&(w.x.v[0]&dp_mask)==0)precomp_accept(w,c,keys,values,mask,value_words,count,goal,error,answer,build);
        }
    }
}
#ifdef __CUDACC__
extern "C" __global__ void precomp_clear(u32 *keys,u32 slots){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid<slots)keys[tid]=~0u;
}
extern "C" __global__ void precomp_build(W *states,u32 *prefix,const W *table,const Params *params,
    u32 *keys,u32 *values,u32 mask,u32 value_words,u32 *count,u32 goal,u32 *error,u32 *answer,u32 threads,u32 iterations,u32 dp_mask){
    precomp_walk_body(states,prefix,table,params,keys,values,mask,value_words,count,goal,error,answer,threads,iterations,dp_mask,true);
}
extern "C" __global__ void precomp_search(W *states,u32 *prefix,const W *table,const Params *params,
    u32 *keys,u32 *values,u32 mask,u32 value_words,u32 *count,u32 goal,u32 *error,u32 *answer,u32 threads,u32 iterations,u32 dp_mask){
    precomp_walk_body(states,prefix,table,params,keys,values,mask,value_words,count,goal,error,answer,threads,iterations,dp_mask,false);
}
extern "C" __global__ void precomp_target(const W *seeds,W *states,const Params *params,W q,u32 threads){
    u32 tid=blockIdx.x*blockDim.x+threadIdx.x;if(tid>=threads)return;
    CoalescedWalks input={(u32*)seeds,tid,threads},output={(u32*)states,tid,threads};
    for(int i=0;i<BATCH;++i)output.set(i,input.get(i));
    bconstant(output,q,*params);
    for(int i=0;i<BATCH;++i){W w=output.get(i);w.a=input.get(i).a;w.b=U{{1,0,0}};output.set(i,w);}
}
#endif
