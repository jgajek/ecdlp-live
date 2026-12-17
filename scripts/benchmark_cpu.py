"""Benchmark actual daily curve solves with fresh state and verified proofs.

Uses supplied signed historical beacons offline. Never submits. No synthetic
targets, walk rates, extrapolations or component timings enter the ledger.
"""
import argparse
import ctypes
from contextlib import contextmanager
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import time
from audit_ecdsa import CURVES as AUDITED_WEIERSTRASS_CURVES, audit

ROOT=Path(__file__).resolve().parents[1]
# Every accepted curve has a second, independent integer-arithmetic proof audit.
# The remaining catalog curves need a corresponding auditor before inclusion.
CURVES=tuple(sorted(AUDITED_WEIERSTRASS_CURVES))
CRANDALL_CURVES={'ecdlp-36','ecdlp-52','ecdlp-64','ecdlp-80','ecdlp-96','ss-36','ss-52'}
START='<!-- actual-solves:start -->';END='<!-- actual-solves:end -->'
METHODS={'auto':[], 'native':['--backend','native'],
         'native-none':['--backend','native','--orbit','none'],
         'crandall':['--backend','crandall'],
         'crandall-none':['--backend','crandall','--orbit','none'],
         'word-negation':['--backend','word-negation'],
         'word-seeded':['--backend','word-seeded'],
         'word-seeded-negation':['--backend','word-seeded-negation'],
         'mov':['--backend','mov'], 'mov-none':['--backend','mov','--orbit','none'],
         'generic':['--backend','generic']}


def applicable(curve,method):
    if method.startswith('mov'):return curve.startswith('ss-')
    if method.startswith('word-'):return curve in ('ecdlp-80','ecdlp-96')
    if method.startswith('crandall'):return curve in CRANDALL_CURVES
    return True


@contextmanager
def prevent_system_sleep():
    """Keep a Windows benchmark awake without forcing the display to stay on."""
    if os.name != 'nt':
        yield
        return
    set_state=ctypes.windll.kernel32.SetThreadExecutionState
    set_state.argtypes=[ctypes.c_uint32]
    set_state.restype=ctypes.c_uint32
    continuous=0x80000000
    system_required=0x00000001
    if not set_state(continuous|system_required):
        raise OSError('cannot inhibit system sleep during benchmark')
    try:
        yield
    finally:
        set_state(continuous)


def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()


def machine():
    cpu=platform.processor() or 'unknown'
    if os.name=='nt':
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,r'HARDWARE\DESCRIPTION\System\CentralProcessor\0') as key:
            cpu=winreg.QueryValueEx(key,'ProcessorNameString')[0].strip()
    return dict(cpu=cpu,logical_cpus=os.cpu_count(),os=platform.platform(),arch=platform.machine())


def pin(process,threads):
    if os.name=='nt':
        api=ctypes.windll.kernel32
        get=api.GetProcessAffinityMask
        get.argtypes=[ctypes.c_void_p,ctypes.POINTER(ctypes.c_size_t),ctypes.POINTER(ctypes.c_size_t)]
        get.restype=ctypes.c_int
        available,system=ctypes.c_size_t(),ctypes.c_size_t()
        if not get(ctypes.c_void_p(-1),ctypes.byref(available),ctypes.byref(system)):
            raise OSError('cannot read benchmark affinity')
        mask=available.value
        if threads==1:mask &= -mask
        set_mask=api.SetProcessAffinityMask
        set_mask.argtypes=[ctypes.c_void_p,ctypes.c_size_t];set_mask.restype=ctypes.c_int
        if not set_mask(int(process._handle),mask):raise OSError('cannot pin benchmark child')
        return hex(mask)
    if hasattr(os,'sched_getaffinity'):
        cpus=os.sched_getaffinity(0);chosen={min(cpus)} if threads==1 else cpus
        os.sched_setaffinity(process.pid,chosen);return sorted(chosen)
    return 'unavailable'


def execute(command,directory,seconds,threads=None):
    start=time.perf_counter()
    process=subprocess.Popen(command,cwd=directory,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                             text=True,encoding='utf-8',creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    affinity=None
    try:
        if threads is not None:affinity=pin(process,threads)
        stdout,stderr=process.communicate(timeout=seconds);status='exited'
    except subprocess.TimeoutExpired:
        process.kill();stdout,stderr=process.communicate();status='wall budget'
    except BaseException:
        process.kill();process.communicate();raise
    return dict(exit_code=process.returncode,status=status,wall_seconds=time.perf_counter()-start,
                stdout=stdout,stderr=stderr,affinity=affinity)


def validate_proof(proof,item,beacon):
    if (proof['curve_id']!=item['curve'] or proof['handle']!='CPU_BENCH'
            or proof['beacon']!=beacon or proof['threads']!=item['threads']):
        raise ValueError('proof does not match the exact benchmark case')
    if item['method']=='word-negation' and not proof['engine_revision'].endswith(
            ('+crandall-word-negation-v1','+crandall-word-negation-v2')):
        raise ValueError('proof did not use the word-negation engine')
    if item['method']=='word-seeded' and not proof['engine_revision'].endswith(
            '+crandall-word-seeded-v1'):
        raise ValueError('proof did not use the word-seeded engine')
    if item['method']=='word-seeded-negation' and not proof['engine_revision'].endswith(
            '+crandall-word-seeded-negation-v1'):
        raise ValueError('proof did not use the word-seeded-negation engine')
    audit(proof)  # independent curve/subgroup, canonical message and ECDSA checks


def summaries(report):
    groups={}
    for x in report['runs']:
        groups.setdefault((x['curve'],x['threads'],x['method']),[]).append(x)
    if report.get('complete'):
        expected={(b['date'],r,c,m) for b in report['beacons'] for r in range(report['repeats'])
                  for c in report['curves'] for m in report['methods']
                  if applicable(c,m)}
        actual={(x['date'],x['repeat'],x['curve'],x['method']) for x in report['runs']}
        if actual!=expected or len(actual)!=len(report['runs']):
            raise ValueError('completed series has missing or duplicate cases')
    result=[]
    for (curve,threads,method),items in groups.items():
        complete=[x for x in items if x['status']=='verified']
        expected=len(report['beacons'])*report['repeats']
        identities=[(x['date'],x['repeat']) for x in items]
        if len(identities)!=len(set(identities)):raise ValueError('duplicate benchmark case')
        all_done=len(complete)==expected and len(items)==expected
        result.append(dict(curve=curve,threads=threads,method=method,verified=len(complete),expected=expected,
                           median_wall_seconds=statistics.median(x['solve_wall_seconds'] for x in complete) if all_done else None,
                           median_compute_ms=statistics.median(x['compute_ms'] for x in complete) if all_done else None))
    return result


def run(args):
    binary=args.binary.resolve(strict=True)
    if args.out.exists():raise ValueError('choose a fresh output directory; existing runs are never overwritten')
    work=[(curve,method) for curve in args.curves for method in args.methods
          if applicable(curve,method)]
    if not work:raise ValueError('no selected method applies to the selected curves')
    beacons=[]
    for date in args.dates:
        dt.date.fromisoformat(date)
        path=(args.beacon_directory/f'beacon-{date}.json').resolve(strict=True)
        value=json.loads(path.read_text(encoding='utf-8'))
        beacons.append(dict(date=date,path=path,beacon=value,sha256=sha(path)))
    args.out.mkdir(parents=True)
    directory=args.out.resolve()
    report=dict(schema='ecdlp-participant/actual-curve-benchmarks/v1',utc=dt.datetime.now(dt.timezone.utc).isoformat(),
                machine=machine(),binary_version=subprocess.check_output([str(binary),'--version'],text=True).strip(),
                binary_sha256=sha(binary),threads=args.threads,repeats=args.repeats,seconds=args.seconds,
                grace=args.grace,conditions=args.conditions,curves=args.curves,methods=args.methods,
                beacons=[{k:v for k,v in x.items() if k!='path'} for x in beacons],runs=[],complete=False)
    source_record=binary.parent/'SOURCE.txt'
    if source_record.is_file():report['source_record']=source_record.read_text(encoding='utf-8')
    def save():
        pending=directory/'results.pending'
        pending.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
        pending.replace(directory/'results.json')
    save()
    for repeat in range(args.repeats):
        for index,beacon in enumerate(beacons):
            order=work if (repeat+index)%2==0 else list(reversed(work))
            for curve,method in order:
                label=f'{repeat}-{beacon["date"]}-{curve}-{method}'
                case=directory/'cases'/label;case.mkdir(parents=True)
                command=[str(binary),'solve','--curve',curve,'--handle','CPU_BENCH','--date',beacon['date'],
                         '--beacon',str(beacon['path']),'--threads',str(args.threads),'--max-seconds',str(args.seconds),
                         '--out','proof.json',*METHODS[method]]
                if method!='auto' or curve in ('ecdlp-80','ecdlp-96'):
                    command += ['--checkpoint','checkpoint.bin']
                result=execute(command,case,args.seconds+args.grace,args.threads)
                (case/'solve.stdout').write_text(result['stdout'],encoding='utf-8')
                (case/'solve.stderr').write_text(result['stderr'],encoding='utf-8')
                item=dict(repeat=repeat,date=beacon['date'],round=beacon['beacon']['round'],curve=curve,method=method,
                          threads=args.threads,affinity=result['affinity'],status='incomplete',
                          command=['ecdlp',*command[1:]],observed_wall_seconds=result['wall_seconds'])
                item['command'][item['command'].index('--beacon')+1]=f'fixtures/beacon-{beacon["date"]}.json'
                proof_path=case/'proof.json'
                if result['exit_code']==0 and result['status']=='exited':
                    proof=json.loads(proof_path.read_text(encoding='utf-8'))
                    validate_proof(proof,item,beacon['beacon'])
                    verified=execute([str(binary),'verify',str(proof_path)],case,30)
                    (case/'verify.stdout').write_text(verified['stdout'],encoding='utf-8')
                    (case/'verify.stderr').write_text(verified['stderr'],encoding='utf-8')
                    if verified['exit_code']!=0 or verified['status']!='exited':raise ValueError('native proof verification failed')
                    item.update(status='verified',solve_wall_seconds=result['wall_seconds'],compute_ms=proof['compute_ms'],
                                verify_wall_seconds=verified['wall_seconds'],proof_sha256=sha(proof_path),
                                proof=str(proof_path.relative_to(directory).as_posix()),engine_revision=proof['engine_revision'],
                                native_beacon_target_signature_verified=True,independent_ecdsa_verified=True)
                elif proof_path.exists():
                    raise ValueError('unsuccessful benchmark left an unexpected proof; inspect before publishing')
                elif result['status']!='wall budget' and not any(word in result['stderr'] for word in ('solver stopped:','stopped after','without recovering','solve budget expired')):
                    item['status']='error';report['runs'].append(item);save()
                    raise RuntimeError(f'{label}: {result["stderr"][-2000:]}')
                report['runs'].append(item);save()
                print(f'{label}: '+(f'verified actual solve in {item["solve_wall_seconds"]:.3f}s' if item['status']=='verified' else 'incomplete; excluded from timings'),flush=True)
    if sha(binary)!=report['binary_sha256']:raise ValueError('binary changed during benchmark')
    report['complete']=True;report['summary']=summaries(report);save()


def render(args):
    source=args.report.resolve();root=source.parent
    report=json.loads(source.read_text(encoding='utf-8'))
    if report.get('schema')!='ecdlp-participant/actual-curve-benchmarks/v1' or not report.get('complete'):
        raise ValueError('refusing an unfinished benchmark series')
    summary=summaries(report)
    destination=args.publish_directory.resolve()
    if destination.exists():raise ValueError('choose a new published snapshot directory')
    text=args.document.read_text(encoding='utf-8')
    if text.count(START)!=1 or text.count(END)!=1 or text.index(START)>=text.index(END):
        raise ValueError('document needs exactly one ordered marker pair')
    proofs=[]
    for item in report['runs']:
        if item['status']!='verified':continue
        if Path(item['proof']).is_absolute() or '..' in Path(item['proof']).parts:
            raise ValueError('proof path must stay inside the raw run')
        path=(root/item['proof']).resolve()
        if not path.is_relative_to(root) or sha(path)!=item['proof_sha256']:raise ValueError('proof path/hash mismatch')
        beacon=next(x['beacon'] for x in report['beacons'] if x['date']==item['date'])
        validate_proof(json.loads(path.read_text(encoding='utf-8')),item,beacon)
        if not item.get('native_beacon_target_signature_verified') or not item.get('independent_ecdsa_verified'):
            raise ValueError('missing dual verification evidence')
        if args.binary is None:raise ValueError('native verifier is required for publication')
        checked=execute([str(args.binary.resolve(strict=True)),'verify',str(path)],path.parent,30)
        if checked['exit_code']!=0 or checked['status']!='exited':
            raise ValueError('native publication proof verification failed')
        proofs.append((path,item['proof']))
    single_method=len(report['methods'])==1
    leaders=[]
    for curve in report['curves']:
        candidates=[x for x in summary if x['curve']==curve and x['median_wall_seconds'] is not None]
        if candidates:
            best=min(candidates,key=lambda x:x['median_wall_seconds'])
            unfinished=any(x['curve']==curve and x['median_wall_seconds'] is None for x in summary)
            coverage='Single method measured' if single_method else ('Other methods incomplete' if unfinished else 'All scheduled methods finished')
            leaders.append(f"| `{curve}` | `{best['method']}` | {best['median_wall_seconds']:.3f} s | {coverage} |")
        else:leaders.append(f'| `{curve}` | No completed solve | — | No solve-time ranking |')
    link=os.path.relpath(destination/'results.json',args.document.resolve().parent).replace(os.sep,'/')
    lines=[f"Snapshot: **{report['utc'][:10]}**, `{report['binary_version']}`, **{report['machine']['cpu']}**, {report['threads']} CPU workers.",
           '',f"Actual project dates: {', '.join(x['date'] for x in report['beacons'])}; {report['repeats']} fresh {'run' if report['repeats']==1 else 'runs'} per date/method. Budget {report['seconds']} s plus {report['grace']} s process grace. No submissions.",
           '',f"Client SHA-256: `{report['binary_sha256']}`. [Raw measurements and signed proof paths]({link}).",
           '',f"Conditions: {report['conditions']}", '',
           '| Curve | '+('Measured method' if single_method else 'Lowest complete median in this sample')+' | Time | Comparison coverage |',
           '|---|---|---:|---|',*leaders,'',
           ('Only one method was measured, so this snapshot establishes no method ranking.' if single_method else 'The leading method is selected only from methods that finished every listed challenge. When another method is incomplete, an overall winner is unproven. Results do not establish a winner beyond these rounds or outside the listed methods.'), '',
           '| Curve | Method | Verified actual solves | Median complete wall time |',
           '|---|---|---:|---:|']
    for x in summary:
        wall='—' if x['median_wall_seconds'] is None else f"{x['median_wall_seconds']:.3f} s"
        lines.append(f"| `{x['curve']}` | `{x['method']}` | {x['verified']}/{x['expected']} | {wall} |")
    lines += ['', 'Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.', '']
    destination.mkdir(parents=True)
    for path,relative in proofs:
        out=destination/relative;out.parent.mkdir(parents=True,exist_ok=True);out.write_bytes(path.read_bytes())
    report['publication_verifier_sha256']=sha(args.binary.resolve(strict=True))
    report['raw_report_sha256']=sha(source)
    (destination/'results.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
    generated='\n'.join(lines)
    text=text[:text.index(START)+len(START)]+'\n\n'+generated+'\n'+text[text.index(END):]
    args.document.write_text(text,encoding='utf-8')


def positive(value):
    n=int(value)
    if n<1:raise argparse.ArgumentTypeError('must be positive')
    return n


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    modes=parser.add_subparsers(dest='mode',required=True)
    p=modes.add_parser('run');p.add_argument('--binary',type=Path,required=True);p.add_argument('--out',type=Path,required=True)
    p.add_argument('--curves',nargs='+',choices=CURVES,default=['ecdlp-36','ecdlp-52','ecdlp-64','ss-36','ss-52'])
    p.add_argument('--methods',nargs='+',choices=tuple(METHODS),default=['auto','native','native-none','mov','mov-none'])
    p.add_argument('--dates',nargs='+',default=['2026-12-06','2026-12-07','2026-12-08'])
    p.add_argument('--beacon-directory',type=Path,default=ROOT/'fixtures')
    p.add_argument('--threads',type=positive,default=os.cpu_count() or 1)
    p.add_argument('--seconds',type=positive,default=60);p.add_argument('--grace',type=positive,default=10)
    p.add_argument('--repeats',type=positive,default=1)
    p.add_argument('--conditions',default='Other compute jobs stopped. Available CPU affinity mask retained. Power, thermals and caches uncontrolled; short sample, not sustained-load certification.')
    p=modes.add_parser('render');p.add_argument('--report',type=Path,required=True)
    p.add_argument('--binary',type=Path,required=True)
    p.add_argument('--document',type=Path,required=True);p.add_argument('--publish-directory',type=Path,required=True)
    args=parser.parse_args()
    if args.mode=='run':
        args.curves=list(dict.fromkeys(args.curves));args.methods=list(dict.fromkeys(args.methods));args.dates=list(dict.fromkeys(args.dates))
        if args.threads>1024:parser.error('threads must be <=1024')
        with prevent_system_sleep():
            run(args)
    else:render(args)


if __name__=='__main__':main()
