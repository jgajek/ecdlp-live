"""Windows script contract checks with real proof fixtures and a fake CLI.

No GPU executes and no performance result is produced by these tests.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from audit_ecdsa import audit

ROOT = Path(__file__).resolve().parents[1]
BINARY = None


@unittest.skipUnless(os.name == 'nt', 'Windows PowerShell collection contract')
class WorkstationScriptTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="CUDA collector test ' ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.output = self.root / 'results folder'
        self.calls = self.root / 'calls.jsonl'
        fake = self.root / 'fake.py'
        fake.write_text('''import json,os,subprocess,sys
from pathlib import Path
args=sys.argv[1:]
with open(os.environ['CALL_LOG'],'a') as f:f.write(json.dumps(args)+'\\n')
mode=os.environ.get('COLLECTOR_TEST_MODE','ok')
if args==['--version']:print('ecdlp script-contract-test');sys.exit(0)
if args[0]=='cuda-check':
 print(json.dumps({'device':0,'name':'SCRIPT TEST ONLY'}))
 print('hardware diagnostic fixture progress',file=sys.stderr)
 sys.exit(1 if mode=='hardware-failure' else 0)
if args[0]=='verify':sys.exit(subprocess.call([os.environ['NATIVE_BINARY'],*args]))
if args[0]!='solve':raise SystemExit('unexpected command: '+repr(args))
if mode=='budget':
 print('Error: CUDA solver stopped: time budget; checkpoint saved',file=sys.stderr);sys.exit(1)
if mode=='unexpected':
 print('Error: device initialization failed',file=sys.stderr);sys.exit(1)
proof=json.loads(Path(os.environ['PROOF_FIXTURE']).read_text(encoding='utf-8'))
# Runtime metadata is unsigned. These changes are script test data only.
proof['threads']=int(args[args.index('--gpu-threads')+1])
proof['engine_revision']='script-contract-test+cuda-mont96-v2'
if mode=='identity':proof['handle']='WRONG'
if mode=='signature':proof['signature_hex']='00'*(len(proof['signature_hex'])//2)
Path(args[args.index('--out')+1]).write_text(json.dumps(proof))
print('solve fixture progress',file=sys.stderr)
sys.exit(1 if mode=='failed-proof' else 0)
''', encoding='utf-8')
        self.client = self.root / 'fake client.cmd'
        self.client.write_bytes((f'@echo off\r\n"{sys.executable}" "{fake}" %*\r\nexit /b %errorlevel%\r\n').encode())
        (self.root / 'nvidia-smi.cmd').write_bytes(b'@echo off\r\necho SCRIPT TEST ONLY\r\nexit /b 0\r\n')
        self.environment = dict(os.environ, CALL_LOG=str(self.calls), NATIVE_BINARY=str(BINARY),
                                PROOF_FIXTURE=str(ROOT/'fixtures/benchmark-proof-2026-12-08-ecdlp36.json'))
        self.environment['PATH'] = str(self.root) + os.pathsep + self.environment['PATH']
        # A PowerShell 7 parent can export its incompatible module search path.
        # Let the Windows PowerShell 5 child construct its own standard paths.
        self.environment.pop('PSModulePath', None)

    def collect(self, mode='ok', curve='ecdlp-36'):
        environment = dict(self.environment, COLLECTOR_TEST_MODE=mode)
        return subprocess.run(['powershell.exe','-NoProfile','-ExecutionPolicy','Bypass','-File',
                               str(ROOT/'scripts/test-cuda.ps1'),'-Binary',str(self.client),
                               '-OutputDirectory',str(self.output),'-Curves',curve,
                               '-Handle','CPU_BENCH','-GpuThreads','128','-MaxPoints','2000000','-DpBits','20','-Seconds','1'],
                              capture_output=True,text=True,env=environment,timeout=60)

    def report(self):
        return json.loads((self.output/'results.json').read_text(encoding='utf-8-sig'))

    def test_actual_proof_required_and_existing_results_preserved(self):
        result = self.collect()
        self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        report = self.report();self.assertTrue(report['complete']);self.assertTrue(report['all_curves_solved'])
        entry = report['runs'][0];self.assertEqual(entry['status'],'verified-native')
        self.assertGreater(entry['solve_wall_seconds'],0)
        self.assertTrue(entry['native_beacon_target_signature_verified'])
        self.assertFalse(entry['independent_ecdsa_verified'])
        proof = self.output/entry['proof'];audit(json.loads(proof.read_text()))
        self.assertEqual(hashlib.sha256(proof.read_bytes()).hexdigest(),entry['proof_sha256'])
        commands = [json.loads(line)[0] for line in self.calls.read_text().splitlines()]
        self.assertEqual(commands,['--version','cuda-check','solve','verify'])
        solve_args = next(json.loads(line) for line in self.calls.read_text().splitlines()
                          if json.loads(line)[0] == 'solve')
        self.assertEqual(solve_args[solve_args.index('--max-points') + 1], '2000000')
        self.assertEqual(report['max_points'], 2000000)
        self.assertEqual(solve_args[solve_args.index('--dp-bits') + 1], '20')
        self.assertEqual(report['dp_bits'], 20)
        before = (self.output/'results.json').read_bytes()
        self.assertNotEqual(self.collect().returncode,0)
        self.assertEqual((self.output/'results.json').read_bytes(),before)

    def test_budget_exhaustion_has_no_solve_time(self):
        result = self.collect('budget');self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        report = self.report();self.assertTrue(report['complete']);self.assertFalse(report['all_curves_solved'])
        self.assertEqual(report['runs'][0]['status'],'incomplete')
        self.assertNotIn('solve_wall_seconds',report['runs'][0])

    def test_bn96_is_accepted_without_turning_an_incomplete_search_into_a_benchmark(self):
        result = self.collect('budget', curve='bn-96')
        self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        report = self.report()
        self.assertEqual(report['runs'][0]['curve'], 'bn-96')
        self.assertEqual(report['runs'][0]['status'], 'incomplete')
        self.assertNotIn('solve_wall_seconds',report['runs'][0])

    def test_bad_identity_signature_and_unexpected_failures_have_no_timing(self):
        for mode in ('identity','signature','unexpected','failed-proof'):
            with self.subTest(mode=mode):
                self.output = self.root / mode
                result = self.collect(mode);self.assertNotEqual(result.returncode,0,result.stdout+result.stderr)
                report = self.report();self.assertFalse(report['complete'])
                self.assertEqual(report['runs'][0]['status'],'error')
                self.assertNotIn('solve_wall_seconds',report['runs'][0])

    def test_failed_hardware_diagnostic_never_starts_solves(self):
        result = self.collect('hardware-failure');self.assertNotEqual(result.returncode,0)
        report = self.report();self.assertFalse(report['complete']);self.assertEqual(report['runs'],[])
        commands = [json.loads(line)[0] for line in self.calls.read_text().splitlines()]
        self.assertNotIn('solve',commands)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',required=True,type=Path)
    args,rest = parser.parse_known_args();BINARY = args.binary.resolve(strict=True)
    unittest.main(argv=[__file__,*rest])
