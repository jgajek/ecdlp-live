"""Independently replay ideal-log implications and full/partial-rank blocks.

By default this repeats the base's full rank audit. --trusted-base-record pins
an already independently audited canonical base record instead; that mode checks
all base equations/residuals/bindings but does not repeat the rank recurrence.
"""
import argparse
import json
from pathlib import Path

from audit_field_logs import audit as audit_base, check_values
from audit_log_system import audit as audit_equations, digest, power_contribution, prepare_witness, witness_polynomial
from audit_polynomial import FIELDS, require, hex_value
from audit_rank import read
from audit_relations import prepare, audit_row, ordered
from audit_schirokauer import full_map

RECORD_FIELDS=('schema','method','curve','source_sha256','system_sha256','context_sha256',
               'solution_sha256','rank_sha256','field_generator','values','quartic_unit_log',
               'quadratic_unit_log','quadratic_unit_image','factor_base_logs_certified','complete_nfs')
UNIT=(3,0,0)


def key(column):
    require(isinstance(column,dict),'expected an ideal column')
    if column.get('kind')=='quadratic-unit':
        ordered(column,('kind',))
        return UNIT
    if column.get('kind') == 'quadratic-exceptional':
        ordered(column, ('kind', 'prime'))
        require(type(column['prime']) is int, 'invalid exceptional column')
        return 2, column['prime'], 0
    ordered(column,('kind','side','prime','root'))
    require(column['kind']=='ideal' and type(column['side']) is int and column['side'] in (0,1) and
            type(column['prime']) is int and type(column['root']) is int,'invalid ideal metadata')
    return column['side'],column['prime'],column['root']


def rebuild(source, unit_data):
    ordered(source,('manifest','rows'))
    plan=prepare(source['manifest'])
    require(not plan[9],'descent requires two-sided rows')
    ell,fields,degrees,polynomial,vectors=unit_data
    require(digest(ordered(source['manifest']['factor_base']['polynomial'],FIELDS)) ==
            digest(ordered(polynomial,FIELDS)),'different descent polynomial')
    require(isinstance(source['rows'],list) and 0<len(source['rows'])<=100000,'invalid source rows')
    inv_f=pow((vectors[0][1]-vectors[0][3])%ell,-1,ell)
    inv_g=pow(vectors[1][1],-1,ell)
    alpha=full_map([0,1],fields[1],ell,ell**degrees[1]-1)[1]*inv_g%ell
    half=alpha*pow(2,-1,ell)%ell
    eighth=pow(8,-1,ell)
    equations=[]
    seen=set()
    previous=-1
    for row in source['rows']:
        index=audit_row(row,plan)
        require(index>previous,'unordered descent source')
        previous=index
        terms={}
        for side,powers in enumerate(row['powers']):
            for power in powers:
                contribution=power_contribution(fields,side,power,row)
                if contribution is None: continue
                column,exponent=contribution
                terms[column]=(terms.get(column,0)+(1 if side==0 else -1)*exponent)%ell
        f,g=[[int(x,16) for x in v] for v in row['full_maps']]
        terms[UNIT]=(half-g[1]*inv_g)%ell
        terms={c:v for c,v in terms.items() if v}
        rhs=-(f[1]-f[3])*inv_f*eighth%ell
        if not terms:
            require(rhs==0,'contradictory zero equation')
            continue
        scale=pow(terms[min(terms)],-1,ell)
        terms={c:v*scale%ell for c,v in sorted(terms.items())}
        rhs=rhs*scale%ell
        signature=(tuple(terms.items()),rhs)
        if signature not in seen:
            seen.add(signature)
            equations.append((terms,rhs))
    require(equations,'no nontrivial source equations')
    return equations


def partial_rank_values(rows, columns, modulus):
    """Independently row-reduce selected augmented rows with all free logs set to zero."""
    matrix=[row[:] for row in rows]
    rank=0;pivot_columns=[]
    for col in range(len(columns)):
        pivot=next((i for i in range(rank,len(matrix)) if matrix[i][col]),None)
        if pivot is None:continue
        matrix[rank],matrix[pivot]=matrix[pivot],matrix[rank]
        inverse=pow(matrix[rank][col],-1,modulus)
        matrix[rank]=[v*inverse%modulus for v in matrix[rank]]
        for i in range(len(matrix)):
            if i==rank:continue
            multiple=matrix[i][col]
            if multiple:
                matrix[i]=[(x-multiple*y)%modulus for x,y in zip(matrix[i],matrix[rank])]
        pivot_columns.append(col);rank+=1
    require(rank==len(rows),'partial-rank witnesses are dependent')
    free=set(range(len(columns)))-set(pivot_columns)
    determined={columns[col]:matrix[i][-1] for i,col in enumerate(pivot_columns)
                if all(matrix[i][j]==0 for j in free)}
    candidate={columns[col]:matrix[i][-1] for i,col in enumerate(pivot_columns)}
    return determined,candidate


def audit(base, certificate, trusted_record=None):
    base=Path(base)
    record=ordered(read(base/'field-logs.json'),RECORD_FIELDS)
    record_hash=digest(record)
    if trusted_record is None:
        audit_base(base)
    else:
        require(isinstance(trusted_record,str) and len(trusted_record)==64 and
                trusted_record==record_hash,'trusted base record hash mismatch')
        audit_equations(base)
        check_values(read(base/'system.json'),read(base/'log-context.json'),read(base/'solution.json'),
                     read(base/'rank.json'),record)
    meta=read(base/'log-context.json')
    unit=meta['unit_maps']
    unit_data=prepare_witness(unit)
    ell=unit_data[0]
    logs={key(c):hex_value(v,ell) for c,v in zip(meta['columns'],record['values'])}
    depths={c:0 for c in logs}
    require(len(logs)==len(record['values']),'duplicate base columns')
    proof=read(certificate)
    ordered(proof,('schema','base_record_sha256','polynomial_sha256','sources','steps')+
            (('blocks',) if 'blocks' in proof else ()))
    blocks=proof.get('blocks',[])
    require(isinstance(blocks,list),'invalid cycle blocks')
    require(((proof['schema']=='ecdlp-participant/sieve-log-extension/v1' and not blocks) or
             (proof['schema']=='ecdlp-participant/sieve-log-extension/v2' and blocks and
              not any(b.get('partial',False) for b in blocks)) or
             (proof['schema']=='ecdlp-participant/sieve-log-extension/v3' and blocks and
              any(b.get('partial',False) for b in blocks))) and
            proof['base_record_sha256']==record_hash and
            proof['polynomial_sha256']==digest(ordered(witness_polynomial(unit),FIELDS)),
            'descent schema or base binding mismatch')
    sources=proof['sources']
    require(isinstance(sources,list) and 1<=len(sources)<=64,'invalid source count')
    require(sum(len(s['rows']) for s in sources)<=100000 and
            sum(len(side) for s in sources for row in s['rows'] for side in row['powers'])+
            2*sum(len(s['rows']) for s in sources)<=1000000,'descent source budget exceeded')
    equations={}
    signatures=set()
    duplicates=0
    for source_index,source in enumerate(sources):
        for row_index,(terms,rhs) in enumerate(rebuild(source,unit_data)):
            signature=(tuple(terms.items()),rhs)
            if signature in signatures:
                duplicates+=1
            else:
                signatures.add(signature)
                equations[source_index,row_index]=(terms,rhs)
    require(isinstance(proof['steps'],list) and
            0<len(proof['steps'])+sum(len(b['columns']) for b in blocks)<=100000,'invalid step count')
    for step in proof['steps']:
        ordered(step,('source','equation','column','logarithm'))
        require(type(step['source']) is int and type(step['equation']) is int,'invalid dependency encoding')
        reference=step['source'],step['equation']
        require(reference in equations,'unknown or duplicate descent equation')
        terms,rhs=equations[reference]
        column=key(step['column'])
        unknown=[c for c in terms if c not in logs]
        require(unknown==[column] and column!=UNIT,'step is not a single-unknown implication')
        remaining=(rhs-sum(v*logs[c] for c,v in terms.items() if c!=column))%ell
        value=remaining*pow(terms[column],-1,ell)%ell
        require(hex_value(step['logarithm'],ell)==value,'wrong descended logarithm')
        depths[column]=1+max((depths[c] for c in terms if c!=column),default=0)
        logs[column]=value
    # Components are discovered with a separate graph traversal. Only a whole
    # bounded component is eligible for the native full-rank block format.
    neighbors={}
    for terms,rhs in equations.values():
        unknown=[c for c in terms if c not in logs]
        require(len(unknown)!=1,'incomplete peeling closure')
        if unknown:
            first=unknown[0]
            for c in unknown:
                neighbors.setdefault(first,set()).add(c)
                neighbors.setdefault(c,set()).add(first)
    components={}
    remaining=set(neighbors)
    while remaining:
        start=min(remaining);component=set();pending=[start]
        while pending:
            c=pending.pop()
            if c in component:continue
            component.add(c);pending.extend(neighbors[c]-component)
        for c in component:components[c]=component
        remaining-=component
    cycle_logs=0
    for block in blocks:
        if block.get('partial',False):
            ordered(block,('columns','logarithms','pivots','partial'))
            require(block['partial'] is True,'invalid partial-rank marker')
            columns=[key(c) for c in block['columns']]
            require(columns==sorted(set(columns)) and columns and all(c not in logs and c!=UNIT for c in columns),
                    'invalid partial-rank columns')
            component=sorted(components.get(columns[0],set()))
            require(len(component)<=128 and set(columns)<=set(component),
                    'partial-rank columns span multiple or oversized components')
            refs=block['pivots']
            require(isinstance(block['logarithms'],list) and len(block['logarithms'])==len(columns) and
                    isinstance(refs,list) and 1<=len(refs)<=len(component),'invalid partial-rank dimensions')
            matrix=[];seen_refs=set();depth=0
            for reference in refs:
                ordered(reference,('source','equation'))
                require(type(reference['source']) is int and type(reference['equation']) is int,
                        'invalid partial-rank pivot reference')
                pair=reference['source'],reference['equation']
                require(pair in equations and pair not in seen_refs,'missing or repeated partial-rank pivot')
                seen_refs.add(pair)
                terms,rhs=equations[pair]
                require(all(c in logs or c in component for c in terms),
                        'partial-rank pivot depends on an outside unknown')
                adjusted=(rhs-sum(a*logs[c] for c,a in terms.items() if c in logs))%ell
                matrix.append([terms.get(c,0) for c in component]+[adjusted])
                depth=max(depth,max((depths[c] for c in terms if c in logs),default=0))
            determined,candidate=partial_rank_values(matrix,component,ell)
            require(sorted(determined)==columns and
                    all(hex_value(value,ell)==determined[c] for c,value in zip(columns,block['logarithms'])),
                    'partial-rank log is not uniquely determined')
            for terms,rhs in equations.values():
                if not any(c in component for c in terms):continue
                if all(c in logs or c in component for c in terms):
                    require(sum(a*(logs[c] if c in logs else candidate.get(c,0)) for c,a in terms.items())%ell==rhs,
                            'partial-rank candidate fails an original equation')
            for c in columns:
                logs[c]=determined[c];depths[c]=depth+1
            cycle_logs+=len(columns)
            continue
        ordered(block,('columns','logarithms','pivots'))
        require(isinstance(block['columns'],list) and 1<=len(block['columns'])<=128,'invalid local cycle dimension')
        columns=[key(c) for c in block['columns']]
        require(columns==sorted(set(columns)) and all(c not in logs and c!=UNIT for c in columns),
                'duplicate, known or invalid cycle ideal')
        require(set(columns)==components.get(columns[0]),'cycle block is not a complete component')
        require(isinstance(block['logarithms'],list) and len(block['logarithms'])==len(columns) and
                isinstance(block['pivots'],list) and len(block['pivots'])==len(columns),'invalid cycle witness dimension')
        matrix=[];references=set();depth=0
        for reference in block['pivots']:
            ordered(reference,('source','equation'))
            require(type(reference['source']) is int and type(reference['equation']) is int,'invalid pivot reference')
            pair=reference['source'],reference['equation']
            require(pair in equations and pair not in references,'missing or repeated pivot equation')
            references.add(pair)
            terms,_=equations[pair]
            require(all(c in logs or c in columns for c in terms),'pivot depends on an outside unknown')
            matrix.append([terms.get(c,0) for c in columns])
            depth=max(depth,max((depths[c] for c in terms if c in logs),default=0))
        # Independently establish full rank by dense row reduction of the
        # original selected coefficients, not the native elimination trace.
        rank=0
        for col in range(len(columns)):
            pivot=next((i for i in range(rank,len(matrix)) if matrix[i][col]),None)
            require(pivot is not None,'cycle pivot rows are rank deficient')
            matrix[rank],matrix[pivot]=matrix[pivot],matrix[rank]
            inverse=pow(matrix[rank][col],-1,ell)
            matrix[rank]=[v*inverse%ell for v in matrix[rank]]
            for i in range(rank+1,len(matrix)):
                multiple=matrix[i][col]
                matrix[i]=[(x-multiple*y)%ell for x,y in zip(matrix[i],matrix[rank])]
            rank+=1
        for c,value in zip(columns,block['logarithms']):
            logs[c]=hex_value(value,ell);depths[c]=depth+1
        cycle_logs+=len(columns)
    unresolved=set()
    for terms,rhs in equations.values():
        unknown={c for c in terms if c not in logs}
        require(len(unknown)!=1,'incomplete descent closure')
        if not unknown:
            require(sum(v*logs[c] for c,v in terms.items())%ell==rhs,'contradictory descended residual')
        unresolved.update(unknown)
    return dict(valid=True,curve=record['curve'],new_ideal_logs=len(proof['steps'])+cycle_logs,
                cyclic_blocks=len(blocks),cycle_ideal_logs=cycle_logs,
                unresolved_ideals=len(unresolved),duplicate_equations=duplicates,
                maximum_dependency_depth=max(depths.values()),
                base_record_sha256=record_hash,base_rank_replayed=trusted_record is None,
                trusted_base_record_pinned=trusted_record is not None,complete_nfs=False)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--logs',type=Path,required=True)
    parser.add_argument('--certificate',type=Path,required=True)
    parser.add_argument('--trusted-base-record',help='SHA-256 of a previously independently audited canonical field-log record')
    args=parser.parse_args()
    try:
        print(json.dumps(audit(args.logs,args.certificate,args.trusted_base_record),indent=2))
    except (ValueError,TypeError,OSError,IndexError,KeyError) as error:
        parser.exit(1,f'Invalid log extension: {error}\n')
