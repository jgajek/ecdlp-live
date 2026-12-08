"""Independently check a stopped native row-band batch and all supplied rows.

Proves the declared grid partition, child identities, positions, exact norm
factors and maps. Does not prove exhaustive search, matrix rank or NFS recovery.
No journal repair or writes are performed. Run only while collection is stopped.
"""
import argparse
import hashlib
import json
from pathlib import Path

from audit_polynomial import require
from audit_relations import VerifiedFactorBase, canonical_manifest, frames, ordered, prepare, uint, load_manifest, audit_storage


def audit(directory, row_visitor=None, verified_base=None):
    directory = Path(directory)
    with (directory/'batch.json').open('rb') as source:
        raw = source.read(64*1024*1024+1)
    require(len(raw) <= 64*1024*1024, 'batch plan exceeds 64 MiB')
    saved=json.loads(raw);require(isinstance(saved,dict),'expected a batch object')
    shared=saved.get('share_base',False)
    if 'share_base' in saved:require(shared is True,'noncanonical shared storage flag')
    plan = ordered(saved, ('schema', 'template', 'ideals', 'row_bands')+(('share_base',) if shared else ()))
    require(plan['schema'] == 'ecdlp-participant/sieve-batch/v2' and plan['ideals'] == [],
            'expected a row-band batch')
    template = plan['template']
    proof = verified_base if verified_base is not None else VerifiedFactorBase(template['factor_base'])
    context = prepare(template, proof)
    audit_storage(directory,template['factor_base'],shared)
    require(not context[9] and context[10] is None, 'expected a two-sided physical grid')
    require(context[7] is None or template.get('cofactor_seed') == 'norm-v1',
            'grid cofactors require norm-based seeds')
    bands = plan['row_bands']
    require(isinstance(bands, list) and 1 <= len(bands) <= 4096, 'invalid band count')
    first, last = context[13], context[2]
    span = last-first+1
    require(len(bands) <= span, 'more bands than grid rows')
    # A carried remainder independently reconstructs the native balanced floor
    # boundaries, including uneven spans and the final one-row band.
    quotient, remainder = divmod(span, len(bands))
    position, carry = first, 0
    canonical_bands, checks = [], []
    rows, finished, points = 0, 0, 0
    for index, band in enumerate(bands):
        require(isinstance(band, list) and len(band) == 2, 'invalid band dimensions')
        low, high = [uint(n, first, last) for n in band]
        carry += remainder
        length = quotient
        if carry >= len(bands):
            carry -= len(bands)
            length += 1
        require([low, high] == [position, position+length-1], 'gap, overlap or unbalanced partition')
        position += length
        canonical_bands.append([low, high])
        points += (2*context[1]+1)*length
        child = directory/'jobs'/f'{index:06}'
        if not (child/'manifest.json').exists():
            require(not (child/'relations.bin').exists(), 'journal without a child manifest')
            checks.append(dict(index=index, low=low, high=high, state='unstarted'))
            continue
        saved = load_manifest(child,shared)
        expected = dict(template, b_min=low, b_max=high)
        require(canonical_manifest(saved) == canonical_manifest(expected), 'child differs from its exact band')
        child_context = prepare(saved, proof)
        cursor, count = 0, 0
        for frame in frames(child, child_context):
            cursor = frame['to']
            count += len(frame['rows'])
            if row_visitor is not None:
                for row in frame['rows']:
                    row_visitor(index, row)
        complete = cursor == (2*context[1]+1)*length
        finished += int(complete)
        rows += count
        checks.append(dict(index=index, low=low, high=high, rows=count, cursor=cursor, finished=complete))
    require(position == last+1 and carry == 0, 'grid does not finish at its declared boundary')
    canonical = dict(schema=plan['schema'], template=json.loads(context[0]), ideals=[], row_bands=canonical_bands)
    if shared:canonical['share_base']=True
    identity = hashlib.sha256(json.dumps(canonical, separators=(',', ':')).encode()).hexdigest()
    return dict(valid=True, curve=template['factor_base']['polynomial']['curve'], bands=len(bands),
                planned_grid_points=points, independently_verified_rows=rows, finished_children=finished,
                plan_sha256=identity, children=checks, complete_nfs=False,
                scope='Complete declared partition, child identity and supplied row mathematics; no exhaustive-search or full-rank claim.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(audit(args.directory), indent=2))
    except (ValueError, TypeError, KeyError, IndexError, OSError) as error:
        parser.exit(1, f'Invalid grid batch: {error}\n')
