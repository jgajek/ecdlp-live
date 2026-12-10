"""Rank unresolved special-q ideals already seen in a checked log system.

This only schedules collection. The native batch collector validates every ideal,
grid, relation and supplied logarithm certificate before using the output.
"""
import argparse
from collections import Counter, defaultdict
from fractions import Fraction
import hashlib
import json
from pathlib import Path


def read(path):
    return json.loads(path.read_text(encoding='utf-8'))


def digest(value):
    return hashlib.sha256(json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()).hexdigest()


def column_key(column):
    return json.dumps(column, sort_keys=True, separators=(',', ':'))


def ideal_key(ideal):
    return ideal['side'], ideal['prime'], ideal['root']


def plan(args):
    if args.jobs < 1 or args.jobs > 4096 or args.q_max < 3:
        raise ValueError('jobs must be 1..4096 and q-max at least 3')
    if args.out.exists():
        raise ValueError('output already exists')
    system = read(args.system_dir / 'system.json')
    context = read(args.system_dir / 'log-context.json')
    logs = read(args.logs_dir / 'field-logs.json')
    log_context = read(args.logs_dir / 'log-context.json')
    if (system.get('schema') != 'ecdlp-participant/sieve-linear-system/v2'
            or context.get('schema') != 'ecdlp-participant/sieve-log-system/v1'
            or logs.get('schema') != 'ecdlp-participant/sieve-field-logs/v1'
            or log_context.get('schema') not in ('ecdlp-participant/sieve-log-system/v1',
                                                 'ecdlp-participant/sieve-log-system/v2')):
        raise ValueError('unexpected system or log schema')
    if (context['system_sha256'] != digest(system)
            or logs['context_sha256'] != digest(log_context)
            or logs['curve'] != system['curve']
            or context['field_generator'] != log_context['field_generator']
            or len(system['rows']) != len(system['rhs'])
            or system['columns'] != len(context['columns'])
            or len(logs['values']) != len(log_context['columns'])):
        raise ValueError('system and certified-log bindings differ')
    known = {column_key(column) for column in log_context['columns']}
    if args.extension:
        extension = read(args.extension)
        if (extension.get('schema') not in ('ecdlp-participant/sieve-log-extension/v1',
                                            'ecdlp-participant/sieve-log-extension/v2',
                                            'ecdlp-participant/sieve-log-extension/v3')
                or extension['base_record_sha256'] != digest(logs)):
            raise ValueError('extension does not bind to the supplied field logs')
        known.update(column_key(step['column']) for step in extension['steps'])
        known.update(column_key(column) for block in extension.get('blocks',[])
                     for column in block['columns'])
    excluded = set()
    for directory in args.exclude_batch:
        batch = read(directory / 'batch.json')
        excluded.update(ideal_key(ideal) for ideal in batch['ideals'])
    for path in args.exclude_nodes:
        nodes = read(path)
        excluded.update(ideal_key(node['column']) for node in nodes['nodes']
                        if node['column']['kind'] == 'ideal')
    columns = context['columns']
    unknown = [column_key(column) not in known for column in columns]
    incidence = defaultdict(list)
    for row in system['rows']:
        indexes = [index for index, _ in row]
        if len(indexes) != len(set(indexes)) or any(index < 0 or index >= len(columns) for index in indexes):
            raise ValueError('invalid equation column index')
        deficit = sum(unknown[index] for index in indexes)
        for index in indexes:
            if unknown[index]:
                incidence[index].append(deficit)
    candidates = []
    for index, column in enumerate(columns):
        if (column['kind'] != 'ideal' or not unknown[index] or index not in incidence
                or column['prime'] > args.q_max or ideal_key(column) in excluded):
            continue
        deficits = incidence[index]
        score = sum((Fraction(1, max(1, deficit - 1)) for deficit in deficits), Fraction())
        candidates.append((index, column, len(deficits), score))
    candidates.sort(key=lambda item: (-item[2], -item[3], item[1]['prime'], item[1]['side'], item[1]['root']))
    chosen = candidates[:args.jobs]
    output = {'schema': 'ecdlp-participant/sieve-q-ideals/v1',
              'ideals': [{key: column[key] for key in ('side', 'prime', 'root')}
                         for _, column, _, _ in chosen]}
    args.out.write_text(json.dumps(output, indent=2) + '\n', encoding='utf-8')
    return {'curve': system['curve'], 'equations': len(system['rows']),
            'unresolved_candidates': len(candidates), 'selected': len(chosen),
            'selected_incidence': dict(sorted(Counter(degree for _, _, degree, _ in chosen).items())),
            'output': str(args.out), 'scope': 'scheduling hint; native batch verification required'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--system-dir', type=Path, required=True)
    parser.add_argument('--logs-dir', type=Path, required=True)
    parser.add_argument('--extension', type=Path)
    parser.add_argument('--exclude-batch', type=Path, action='append', default=[])
    parser.add_argument('--exclude-nodes', type=Path, action='append', default=[])
    parser.add_argument('--q-max', type=int, required=True)
    parser.add_argument('--jobs', type=int, default=256)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(plan(args), indent=2))


if __name__ == '__main__':
    main()
