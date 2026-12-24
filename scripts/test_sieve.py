"""Exercise native sieve linear algebra and independently check its certificates.

This tests a building block, not a complete NFS discrete-logarithm solver.
"""
import argparse
import decimal
import hashlib
import json
import math
import shutil
from pathlib import Path
import subprocess
import tempfile
import time
import unittest
import zipfile
from audit_ecdsa import audit as audit_signature
from audit_polynomial import audit as audit_polynomial
from audit_polynomial_search import audit as audit_polynomial_search
from audit_factor_base import audit as audit_factor_base
from audit_schirokauer import audit as audit_schirokauer
from audit_cofactor import audit as audit_cofactor
from audit_relations import audit as audit_relations, frames as relation_frames, prepare as prepare_relations, audit_row, load_manifest
from audit_units import audit as audit_units
from audit_log_system import audit as audit_log_system
from audit_rank import audit as audit_rank, ORDERS as RANK_ORDERS
from audit_field_logs import unit_image as audit_unit_image
from audit_field_target import audit as audit_field_target
from audit_curve_target import audit as audit_curve_target
from audit_unit_class import audit as audit_unit_class
from audit_mnt4_pairing import audit as audit_mnt4
from audit_q_selection import audit as audit_q_selection
from audit_grid_batch import audit as audit_grid_batch

ROOT = Path(__file__).resolve().parents[1]
BINARY = None
# Published ss-128 subgroup order, pinned in the upstream curve parameters.
ORDER = int("247a1c7db39dc08c77cff318b5bbe2a7", 16)


class SieveTests(unittest.TestCase):
    def test_special_q_batch_skips_ideals_with_certified_logs_and_resumes_without_the_bundle(self):
        archive = ROOT/'fixtures/field-logs-ss36.zip'
        logs = self.root/'certified-logs'
        logs.mkdir()
        with zipfile.ZipFile(archive) as saved:
            for name in saved.namelist():
                (logs/name).write_bytes(saved.read(name))
        source = json.loads((logs/'source.json').read_text(encoding='utf-8'))
        base = self.root/'factor-base.json'
        base.write_text(json.dumps(source['factor_bases'][0]), encoding='utf-8')
        self.call('sieve','collect-batch','--directory',self.root/'invalid-grid',
                  '--grid','--factor-base',base,'--missing-logs',logs,ok=False)
        columns = json.loads((logs/'log-context.json').read_text(encoding='utf-8'))['columns']
        known = {(c['side'], c['prime'], c['root']) for c in columns if c['kind']=='ideal'}
        batch = self.root/'missing-q'
        self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                  '--missing-logs',logs,'--side','quartic','--q-min','68000','--q-max','69000',
                  '--frobenius-q','--jobs','2','--radius','4','--b-max','4','--rows','1',
                  '--workers','3','--seconds','120',timeout=180)
        plan = json.loads((batch/'batch.json').read_text(encoding='utf-8'))
        self.assertEqual(len(plan['ideals']),1)
        self.assertEqual([ideal['prime'] for ideal in plan['ideals']],[68993])
        for ideal in plan['ideals']:
            q,r = ideal['prime'],ideal['root']
            self.assertNotIn((ideal['side'],q,min(r,pow(r,3,q))),known)
        self.assertTrue(json.loads(self.call('sieve','batch-status',batch).stdout)['journals_verified'])
        self.assertTrue(audit_q_selection(batch,68000,69000,2,True,logs)['valid'])
        generated = self.root/'generated-missing-q'
        self.call('sieve','collect-batch','--directory',generated,'--factor-base',base,
                  '--missing-logs',logs,'--generate-q','--side','quartic','--q-min','68000',
                  '--q-max','69000','--frobenius-q','--jobs','1','--radius','4','--b-max','4',
                  '--rows','1','--workers','3','--seconds','120',timeout=180)
        selected = json.loads((generated/'batch.json').read_text(encoding='utf-8'))['ideals']
        self.assertEqual([(ideal['prime'],ideal['root']) for ideal in selected],
                         [(plan['ideals'][0]['prime'],plan['ideals'][0]['root'])])
        self.assertTrue(audit_q_selection(generated,68000,69000,1,True,logs)['valid'])
        roots = next(item['roots'] for item in source['factor_bases'][0]['sides'][0]['ordinary']
                     if item['prime']==68993)
        representatives = [r for r in roots if r<=pow(r,3,68993)]
        logged = next(r for r in representatives if (0,68993,r) in known)
        missing = next(r for r in representatives if (0,68993,r) not in known)
        hints = self.root/'target-ideal-list.json'
        hints.write_text(json.dumps({'schema':'ecdlp-participant/recursive-field-jobs/v1',
                                     'plan_sha256':'a'*64,
                                     'nodes':[{'id':format(i,'064x'),
                                               'column':{'kind':'ideal','side':0,'prime':68993,'root':r}}
                                              for i,r in enumerate((logged,missing),1)]}),encoding='utf-8')
        listed = self.root/'listed-missing-q'
        self.call('sieve','collect-batch','--directory',listed,'--factor-base',base,
                  '--missing-logs',logs,'--q-ideals',hints,'--jobs','1','--radius','4',
                  '--b-max','4','--rows','1','--workers','3','--seconds','120',timeout=180)
        listed_plan = json.loads((listed/'batch.json').read_text(encoding='utf-8'))
        self.assertEqual([(ideal['prime'],ideal['root']) for ideal in listed_plan['ideals']],
                         [(68993,missing)])
        self.assertEqual(audit_q_selection(listed,None,None,1,missing_logs=logs,q_ideals=hints)['plan_sha256'],
                         json.loads(self.call('sieve','batch-status',listed).stdout)['plan_sha256'])
        bad_hints = self.root/'invalid-ideal-list.json'
        bad_hints.write_text(json.dumps({'schema':'ecdlp-participant/sieve-q-ideals/v1',
                                         'ideals':[{'side':0,'prime':68993,'root':1}]}),encoding='utf-8')
        self.call('sieve','collect-batch','--directory',self.root/'invalid-root',
                  '--factor-base',base,'--q-ideals',bad_hints,'--radius','4','--b-max','4',ok=False)
        logs.rename(self.root/'moved-logs')
        hints.rename(self.root/'moved-ideal-list.json')
        self.call('sieve','collect-batch','--directory',batch,'--rows','1','--seconds','30')
        self.call('sieve','collect-batch','--directory',listed,'--rows','1','--seconds','30')
        self.call('sieve','collect-batch','--directory',batch,'--missing-logs',logs,ok=False)
        self.call('sieve','collect-batch','--directory',listed,'--q-ideals',hints,ok=False)
        moved = self.root/'moved-logs'
        self.assertTrue(audit_q_selection(batch,68000,69000,2,True,moved)['valid'])
        record_path = moved/'field-logs.json'
        record = json.loads(record_path.read_text(encoding='utf-8'))
        record['context_sha256'] = '0'*64
        record_path.write_text(json.dumps(record),encoding='utf-8')
        with self.assertRaises(ValueError):
            audit_q_selection(batch,68000,69000,2,True,moved)

    def test_participant_recovers_a_daily_target_from_a_complete_certified_database(self):
        # This is a correctness regression on CI hardware, not a laptop benchmark.
        archive = ROOT/'fixtures/field-logs-ss36.zip'
        manifest = json.loads((ROOT/'fixtures/field-logs-ss36.json').read_text())
        self.assertEqual(hashlib.sha256(archive.read_bytes()).hexdigest(), manifest['archive_sha256'])
        logs = self.root/'certified-logs'
        logs.mkdir()
        names = {'field-logs.json', 'log-context.json', 'rank.json',
                 'solution.json', 'source.json', 'system.json'}
        self.assertEqual(set(manifest['files']), names)
        with zipfile.ZipFile(archive) as saved:
            self.assertEqual(set(saved.namelist()), names)
            self.assertEqual(len(saved.infolist()), len(names))
            for name in names:
                metadata = manifest['files'][name]
                self.assertLessEqual(metadata['bytes'], 64*1024*1024)
                self.assertEqual(saved.getinfo(name).file_size, metadata['bytes'])
                data = saved.read(name)
                self.assertEqual(hashlib.sha256(data).hexdigest(), metadata['sha256'])
                (logs/name).write_bytes(data)
        proof_path = self.root/'daily-proof.json'
        self.call('solve', '--curve', 'ss-36', '--handle', 'CPU_BENCH',
                  '--date', '2026-12-08', '--beacon', ROOT/'fixtures/beacon-2026-12-08.json',
                  '--field-logs', logs, '--threads', '3', '--max-seconds', '600',
                  '--out', proof_path, timeout=630)
        proof = json.loads(proof_path.read_text())
        self.assertEqual(proof['threads'], 3)
        self.assertEqual(proof['total_ops'], 0)
        self.call('verify', proof_path)
        audit_signature(proof)
        warm_path = self.root/'daily-proof-preloaded.json'
        self.call('solve', '--curve', 'ss-36', '--handle', 'CPU_BENCH',
                  '--date', '2026-12-08', '--beacon', ROOT/'fixtures/beacon-2026-12-08.json',
                  '--field-logs', logs, '--preload-field-logs', '--preload-seconds', '600',
                  '--beacon-wait-seconds', '30', '--threads', '3', '--max-seconds', '600',
                  '--out', warm_path, timeout=630)
        warm = json.loads(warm_path.read_text())
        self.assertEqual(warm['total_ops'], 0)
        for field in ('curve_id', 'handle', 'beacon', 'public_key_compressed',
                      'message', 'signature_hex'):
            self.assertEqual(warm[field], proof[field], field)
        self.call('verify', warm_path)
        audit_signature(warm)
        invalid_forest = self.root/'invalid-preload-forest'
        invalid_forest.mkdir()
        (invalid_forest/'plan.json').write_text('{}', encoding='utf-8')
        early_error = self.call('solve', '--curve', 'ss-36', '--handle', 'CPU_BENCH',
                                '--date', '2026-12-08', '--beacon', self.root/'missing-beacon.json',
                                '--field-logs', logs, '--sieve-descent', invalid_forest,
                                '--preload-field-logs', '--preload-seconds', '600',
                                '--beacon-wait-seconds', '5', '--threads', '3', '--max-seconds', '600',
                                '--out', self.root/'invalid-preload-proof.json', ok=False,
                                timeout=630)
        self.assertIn('not a prepared field-descent workspace', early_error.stderr)
        invalid_path = self.root/'preload-without-date.json'
        self.call('solve', '--curve', 'ss-36', '--handle', 'CPU_BENCH',
                  '--beacon', ROOT/'fixtures/beacon-2026-12-08.json',
                  '--field-logs', logs, '--preload-field-logs', '--out', invalid_path,
                  ok=False)
        self.assertFalse(invalid_path.exists())
        for name in names:
            self.assertEqual(hashlib.sha256((logs/name).read_bytes()).hexdigest(),
                             manifest['files'][name]['sha256'])

    def test_parallel_sparse_solve_kernel_and_rank_replay_preserve_exact_answers(self):
        n = 128
        rows = [[(j, 5 if j == i else 1+j % 3) for j in range(i, min(n, i+48))]
                for i in range(n)]
        rows += rows[:4]
        expected = list(range(2,n+2))
        rhs = [format(sum(expected[j]*c for j,c in row) % ORDER,'x') for row in rows]
        self.save(n,rows,rhs)
        system = json.loads(self.system.read_text())
        for block in (1,4,16):
            answers = []
            for threads in (1,3):
                self.certificate = self.root/f'solve-{block}-{threads}.json'
                self.linear('solve','--threads',str(threads),'--block-size',str(block))
                self.assertEqual(self.independent(system),expected)
                answers.append(json.loads(self.certificate.read_text()))
            for key in ('system_sha256','vector','matrix_applications','attempts'):
                self.assertEqual(answers[0][key],answers[1][key])
        self.certificate = self.root/'filtered-parallel.json'
        self.linear('solve','--threads','3','--filter','--block-size','4')
        self.assertEqual(self.independent(system),expected)
        proofs = []
        for threads in (1,3):
            self.certificate = self.root/f'rank-parallel-{threads}.json'
            self.rank('--threads',str(threads))
            proof = json.loads(self.certificate.read_text())
            self.assertTrue(audit_rank(system,proof)['full_column_rank'])
            self.call('sieve','verify-rank','--system',self.system,'--certificate',self.certificate,
                      '--threads',str(4-threads))
            proofs.append(proof)
        self.assertEqual(proofs[0],proofs[1])
        self.save(n+1,rows,None)
        system = json.loads(self.system.read_text())
        self.certificate = self.root/'kernel-parallel.json'
        self.linear('kernel','--threads','3')
        self.independent(system)

    def test_sparse_thread_limits_fail_before_writing_certificates(self):
        self.save(1,[[(0,1)]],['1'])
        for threads in ('0','257'):
            self.linear('solve','--threads',threads,ok=False)
            self.assertFalse(self.certificate.exists())
            self.rank('--threads',threads,ok=False)
            self.assertFalse(self.certificate.exists())

    def test_field_log_thread_limits_fail_before_files_or_workspaces_are_opened(self):
        missing = self.root/'missing'
        output = self.root/'output'
        commands = [
            ('certify-field-logs', '--directory', missing, '--solution', missing,
             '--rank', missing, '--out', output),
            ('verify-field-logs', missing),
            ('field-target', '--logs', missing, '--element=1,1', '--out', output),
            ('curve-target', '--logs', missing, '--target=1,1', '--out', output),
            ('field-lift', '--logs', missing, '--coefficients=1,1', '--out', output),
            ('extend-field-logs', '--logs', missing, '--snapshots', missing, '--out', output),
            ('verify-log-extension', '--logs', missing, '--certificate', missing),
            ('descend-ideal', '--logs', missing, '--directory', output),
            ('prepare-descent', '--logs', missing, '--factor-base', missing, '--directory', output),
        ]
        for command in commands:
            help_text = self.call('sieve', command[0], '--help').stdout
            self.assertIn('--threads', help_text)
            for threads in ('0', '257'):
                with self.subTest(command=command[0], threads=threads):
                    result = self.call('sieve', *command, '--threads', threads, ok=False)
                    self.assertIn("invalid value", result.stderr)
                    self.assertIn("--threads", result.stderr)
                    self.assertFalse(output.exists())
                    self.assertFalse(missing.exists())
        # The participant CLI permits larger rho budgets, but field-log algebra
        # rejects them before reading a beacon or touching the supplied paths.
        result = self.call('solve', '--curve', 'ss-36', '--handle', 'CPU_BENCH',
                           '--field-logs', missing, '--beacon', missing, '--out', output,
                           '--threads', '257', ok=False)
        self.assertIn('field-log algebra supports between one and 256 CPU workers', result.stderr)
        self.assertFalse(output.exists())

    def test_block_krylov_solves_original_filtered_and_unfiltered_systems_with_portable_certificates(self):
        n=7
        dense=[[1+int(i==j) for j in range(n)] for i in range(n)]+[[i+j+2 for j in range(n)] for i in range(3)]
        expected=list(range(2,n+2))
        rows=[list(enumerate(row)) for row in dense]
        rhs=[format(sum(a*b for a,b in zip(row,expected))%ORDER,'x') for row in dense]
        system=self.save(n,rows,rhs)
        for filtered in [False,True]:
            for width in [2,3,4,16]:
                self.certificate=self.root/f'block-{width}-{filtered}.json'
                result=self.linear('solve','--block-size',str(width),*(['--filter'] if filtered else []))
                self.assertEqual(self.independent(system),expected)
                self.call('sieve','verify-linear','--system',self.system,'--certificate',self.certificate)
                stats=json.loads(next(line.split(': ',1)[1] for line in result.stderr.splitlines() if line.startswith('Sparse block search: ')))
                self.assertTrue(stats['verified']);self.assertEqual(stats['width'],min(n,width))
                self.assertLessEqual(stats['block_scans'],2*math.ceil(n/width))
                original=self.certificate.read_bytes()
                self.linear('solve','--block-size',str(width),ok=False)
                self.assertEqual(self.certificate.read_bytes(),original)

    def test_block_krylov_rejects_bad_flags_and_exhausted_or_inconsistent_searches_without_output(self):
        for width in ['0','17']:
            self.linear('solve','--block-size',width,ok=False)
            self.assertFalse(self.certificate.exists())
        self.save(2,[[(0,1)],[(1,1)]])
        result=self.linear('kernel','--block-size','2',ok=False)
        self.assertIn('requires affine solve mode',result.stderr)
        self.save(2,[[],[]],['1','0'])
        result=self.linear('solve','--block-size','4','--attempts','1',ok=False)
        self.assertIn('block Krylov search exhausted',result.stderr)
        self.assertFalse(self.certificate.exists())

    def test_block_krylov_budget_stops_inside_a_large_sparse_pass(self):
        n=960
        self.save(n,[[(j,1+int(i==j)) for j in range(n)] for i in range(n)],['1']*n)
        result=self.linear('solve','--block-size','16','--seconds','1',ok=False)
        self.assertIn('stopped before a verified result',result.stderr)
        self.assertFalse(self.certificate.exists())

    def test_quadratic_target_logs_match_independent_maps_hensel_and_field_powers(self):
        from audit_quadratic_targets import audit
        result=audit(ROOT)
        self.assertTrue(result['valid'])
        self.assertEqual(result['lifts'],100)
        self.assertEqual(result['exceptional_lifts'],83)

    def test_wide_target_exceptional_vectors_match_independent_hensel_oracle(self):
        from generate_exceptional_target_vectors import generate
        from audit_quadratic_exceptions import contribution
        fixture=json.loads((ROOT/'fixtures/quadratic-target-vectors.json').read_text(encoding='utf-8'))
        self.assertEqual(generate(),fixture)
        wide=[row for row in fixture['vectors'] if row['exponent']>192]
        self.assertGreaterEqual(len(wide),12)
        # Wider target valuations must not loosen the relation-journal format.
        for row in wide:
            with self.assertRaises(ValueError):
                contribution([-int(row['v']),int(row['u']),int(row['v'])],row['prime'],
                             int(row['a']),int(row['b']),row['exponent'])

    def test_shared_disk_bases_preserve_journals_for_every_batch_geometry(self):
        base=self.relation_base()
        for mode in ('plain','grid','adaptive','physical'):
            folders=[]
            for shared in (False,True):
                directory=self.root/f'{mode}-{shared}'
                options=['--grid'] if mode=='grid' else ['--q-min','17','--q-max','257','--side','quartic']
                if mode=='adaptive':options+=['--quadratic-root','--adaptive-q']
                if mode=='physical':options+=['--physical-bound','512','--frobenius-q','--generate-q']
                self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,*options,
                    '--radius','8','--b-max','32','--jobs','4','--rows','1000000','--workers','2',
                    '--large-primes','2','--large-prime-bound','100000','--cofactor-work','1000',
                    '--norm-cofactor-seeds',*(['--share-base'] if shared else []))
                status=json.loads(self.call('sieve','batch-status',directory).stdout)
                self.assertTrue(status['journals_verified']);self.assertEqual(status['finished_jobs'],4)
                selection=audit_grid_batch(directory) if mode=='grid' else audit_q_selection(directory,17,257,4,mode=='physical')
                self.assertEqual(selection['plan_sha256'],status['plan_sha256'])
                for child in (directory/'jobs').iterdir():
                    self.call('sieve','verify-relations',child);self.assertTrue(audit_relations(child)['valid'])
                folders.append(directory)
            for index in range(4):
                before,after=[directory/'jobs'/f'{index:06}' for directory in folders]
                self.assertEqual(load_manifest(before),load_manifest(after))
                self.assertEqual((before/'relations.bin').read_bytes(),(after/'relations.bin').read_bytes())
                self.assertLess((after/'manifest.json').stat().st_size,(before/'manifest.json').stat().st_size//10)
            self.assertEqual(len(list((folders[1]/'bases').iterdir())),1)

    def test_shared_disk_batch_relocation_prefix_resume_and_self_contained_export(self):
        base=self.relation_base();directory=self.root/'shared'
        self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,'--share-base',
            '--physical-bound','512','--q-min','17','--q-max','257','--side','quartic','--jobs','4',
            '--radius','8','--b-max','64','--workers','2','--rows','1','--large-primes','2',
            '--large-prime-bound','100000','--cofactor-work','1000')
        prefixes={p.name:(p/'relations.bin').read_bytes() for p in (directory/'jobs').iterdir()}
        self.assertEqual(json.loads(self.call('sieve','batch-status',directory).stdout)['rows'],4)
        moved=self.root/'moved shared';directory.rename(moved);base.unlink();(self.root/'polynomial.json').unlink()
        self.call('sieve','collect-batch','--directory',moved,'--share-base',ok=False)
        self.call('sieve','collect-batch','--directory',moved,'--workers','3','--rows','1000000')
        status=json.loads(self.call('sieve','batch-status',moved).stdout)
        self.assertEqual(status['finished_jobs'],4)
        for child in (moved/'jobs').iterdir():
            self.assertTrue((child/'relations.bin').read_bytes().startswith(prefixes[child.name]));audit_relations(child)
        # An interrupted initial child publication has no completed manifest or
        # journal. Recreate only from the exact saved parent and shared pool.
        child=moved/'jobs/000003';before=(child/'manifest.json').read_bytes()
        (child/'manifest.json').unlink();(child/'relations.bin').unlink()
        (child/'manifest.json.json.tmp').write_bytes(b'{interrupted')
        self.call('sieve','collect-batch','--directory',moved,'--rows','1000000')
        self.assertEqual((child/'manifest.json').read_bytes(),before)
        for streaming in (False,True):
            output=self.root/f'portable-{streaming}'
            self.call('sieve','filter-relations' if streaming else 'build-log-system','--batch',moved,
                '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',output,
                *(['--core-bound','10000'] if streaming else ['--compact-sources','--coalesce-sources']))
            self.assertTrue(audit_log_system(output)['valid'])
        # Portable mathematical sources embed their base, independently of the
        # disk-sharing format. Remove access to the original batch entirely.
        moved.rename(self.root/'hidden-original')
        for streaming in (False,True):
            output=self.root/f'portable-{streaming}'
            self.call('sieve','verify-log-system',output);audit_log_system(output)

    def test_shared_disk_pool_policy_reference_and_parent_tampering_preserve_journals(self):
        base=self.relation_base();directory=self.root/'shared'
        self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,'--share-base',
            '--q-min','17','--q-max','257','--side','quartic','--jobs','3','--radius','8','--b-max','32',
            '--large-primes','0','--rows','1')
        journals={p:(p/'relations.bin').read_bytes() for p in (directory/'jobs').iterdir()}
        pool=next((directory/'bases').iterdir());policy=directory/'storage.json';parent=directory/'batch.json'
        child=directory/'jobs/000000';manifest=child/'manifest.json'
        originals={p:p.read_bytes() for p in (pool,policy,parent,manifest)}
        for kind in ('base','missing-base','policy-hash','missing-policy','missing-flag','wrong-flag',
                     'reference-hash','reference-schema','child-geometry','inline-child'):
            if kind=='base':
                value=json.loads(originals[pool]);value['sides'][0]['ordinary'][0]['roots'][0]=0
                pool.write_text(json.dumps(value),encoding='utf-8')
            elif kind=='missing-base':pool.unlink()
            elif kind=='policy-hash':
                value=json.loads(originals[policy]);value['factor_base_sha256']='0'*64
                policy.write_text(json.dumps(value),encoding='utf-8')
            elif kind=='missing-policy':policy.unlink()
            elif kind in ('missing-flag','wrong-flag'):
                value=json.loads(originals[parent])
                if kind=='missing-flag':value.pop('share_base')
                else:value['share_base']=False
                parent.write_text(json.dumps(value),encoding='utf-8')
            else:
                value=json.loads(originals[manifest])
                if kind=='reference-hash':value['manifest']['factor_base']='../outside'
                elif kind=='reference-schema':value['schema']+='invalid'
                elif kind=='child-geometry':value['manifest']['b_max']+=1
                else:value=load_manifest(child)
                manifest.write_text(json.dumps(value),encoding='utf-8')
            self.call('sieve','batch-status',directory,ok=False)
            self.call('sieve','collect-batch','--directory',directory,ok=False)
            out=self.root/('rejected-'+kind)
            rejected=self.call('sieve','filter-relations','--batch',directory,'--core-bound','10000',
                '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out,ok=False)
            self.assertNotIn('no equations remain',rejected.stderr)
            if kind=='inline-child':self.assertIn('storage mode',rejected.stderr)
            self.assertFalse(out.exists())
            if kind in ('base','missing-base','policy-hash','missing-policy','missing-flag','wrong-flag'):
                with self.assertRaises((ValueError,OSError)):audit_q_selection(directory,17,257,3)
            if kind in ('base','missing-base','reference-hash','reference-schema','child-geometry'):
                with self.assertRaises((ValueError,OSError)):audit_relations(child)
            for p,raw in journals.items():self.assertEqual((p/'relations.bin').read_bytes(),raw)
            for p,raw in originals.items():p.write_bytes(raw)
        self.assertTrue(audit_q_selection(directory,17,257,3)['valid'])
        self.call('sieve','collect-batch','--directory',directory,'--rows','1000000')

    def test_shared_disk_setup_recovers_partial_pool_publication_without_overwriting(self):
        base=self.relation_base();seed=self.root/'seed'
        common=['--factor-base',base,'--q-min','17','--q-max','257','--side','quartic',
            '--jobs','2','--radius','4','--b-max','8','--large-primes','0']
        self.call('sieve','collect-batch','--directory',seed,*common,'--share-base')
        for policy_present in (False,True):
            directory=self.root/f'partial-{policy_present}'
            shutil.copytree(seed/'bases',directory/'bases')
            if policy_present:shutil.copyfile(seed/'storage.json',directory/'storage.json')
            before={p.name:p.read_bytes() for p in (directory/'bases').iterdir()}
            self.call('sieve','collect-batch','--directory',directory,*common,ok=False)
            self.assertFalse((directory/'batch.json').exists())
            self.call('sieve','collect-batch','--directory',directory,*common,'--share-base')
            self.assertEqual(before,{p.name:p.read_bytes() for p in (directory/'bases').iterdir()})
            self.assertTrue(audit_q_selection(directory,17,257,2)['valid'])
        bad=self.root/'bad-pool';shutil.copytree(seed/'bases',bad/'bases')
        path=next((bad/'bases').iterdir());path.write_bytes(b'{corrupt')
        self.call('sieve','collect-batch','--directory',bad,*common,'--share-base',ok=False)
        self.assertEqual(path.read_bytes(),b'{corrupt');self.assertFalse((bad/'batch.json').exists())

    def test_shared_disk_batch_recovers_forced_parent_exit_and_torn_journals(self):
        self.check_batch_crash(self.relation_base(),'running-shared',['--side','quartic','--share-base'])

    def test_physical_q_bounds_cover_all_widths_and_catalog_generated_prefixes(self):
        from audit_q_selection import roots, reduced_basis, rectangular_end, adaptive_end
        from audit_relations import sampling_slope
        for curve in ('ss-36','ss-52','ss-128','ss-192','ss-256'):
            polynomial,base=self.root/(curve+'.json'),self.root/(curve+'-base.json')
            self.call('sieve','select-fp2','--curve',curve,'--out',polynomial)
            self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','257','--out',base)
            for shaped in (False,True):
                folders=[]
                for generated in (False,True):
                    batch=self.root/f'{curve}-{shaped}-{generated}'
                    status=json.loads(self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                        '--physical-bound','64','--radius','2','--b-min','2','--b-max','128','--jobs','6',
                        '--q-min','3','--q-max','257','--large-primes','0','--rows','1000000','--workers','2',
                        *(['--quadratic-root'] if shaped else ['--frobenius-q']),
                        *(['--generate-q'] if generated else [])).stdout)
                    self.assertEqual(status['finished_jobs'],6)
                    checked=audit_q_selection(batch,3,257,6,not shaped)
                    self.assertEqual(checked['plan_sha256'],status['plan_sha256'])
                    self.assertEqual(checked['physical_bound'],64)
                    self.assertGreater(checked['trimmed_jobs'],0)
                    for child in sorted((batch/'jobs').iterdir()):
                        self.assertTrue(audit_relations(child)['valid'])
                        job=json.loads((child/'manifest.json').read_text(encoding='utf-8'))
                        context=prepare_relations(job);basis=job['special_q']['basis']
                        slope=sampling_slope(context[3],basis,2,job['b_max'],shaped)
                        for j in range(2,job['b_max']+1):
                            for i in range(-2,3):
                                shifted=i+(slope*j//2**32 if shaped else 0)
                                a,b=(basis[0][k]*shifted+basis[1][k]*j for k in range(2))
                                self.assertLessEqual(max(abs(a),abs(b)),64)
                    folders.append(batch)
                self.assertEqual((folders[0]/'batch.json').read_bytes(),(folders[1]/'batch.json').read_bytes())
                for i in range(6):
                    for name in ('manifest.json','relations.bin'):
                        self.assertEqual((folders[0]/'jobs'/f'{i:06}'/name).read_bytes(),
                                         (folders[1]/'jobs'/f'{i:06}'/name).read_bytes())
        # Find an interval whose first ordinary q does not fit, followed by
        # admissible ideals. This proves exclusion occurs before the job cap.
        base=self.root/'ss-128-base.json'
        template=json.loads((self.root/'ss-128-False-False/batch.json').read_text(encoding='utf-8'))['template']
        fields=prepare_relations(template)[3]
        from audit_cofactor import prime64
        candidates=[(q,r) for q in range(3,258) if prime64(q) for r in roots(fields[1],1,q)]
        for shaped in (False,True):
            fit=adaptive_end if shaped else rectangular_end
            bound=30 if shaped else 25
            fits=lambda q,r:fit(fields,reduced_basis(q,r),3,1,128,bound) is not None
            lo=next(q for q,r in candidates if not fits(q,r) and
                    sum(fits(p,s) for p,s in candidates if p>q)>=4)
            for generated in (False,True):
                batch=self.root/f'skipped-{shaped}-{generated}'
                self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                    '--physical-bound',str(bound),'--radius','3','--b-max','128',
                    '--q-min',str(lo),'--q-max','257','--jobs','4','--large-primes','0',
                    *(['--quadratic-root'] if shaped else []),*(['--generate-q'] if generated else []))
                self.assertEqual(audit_q_selection(batch,lo,257,4)['selected_ideals'],4)

    def test_physical_q_million_bound_preserves_existing_child_bytes(self):
        base=self.relation_base()
        for shaped in (False,True):
            folders=[]
            for physical in (False,True):
                batch=self.root/f'compatible-{shaped}-{physical}'
                self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                    '--radius','2','--b-max','8','--q-min','17','--q-max','100','--side','quartic',
                    '--jobs','4','--rows','1000000','--norm-cofactor-seeds',
                    '--large-primes','2','--large-prime-bound','100000','--cofactor-work','1000',
                    *(['--quadratic-root'] if shaped else ['--frobenius-q']),
                    *(['--physical-bound','1000000'] if physical else []))
                self.assertTrue(audit_q_selection(batch,17,100,4,not shaped)['valid'])
                folders.append(batch)
            for i in range(4):
                for name in ('manifest.json','relations.bin'):
                    self.assertEqual((folders[0]/'jobs'/f'{i:06}'/name).read_bytes(),
                                     (folders[1]/'jobs'/f'{i:06}'/name).read_bytes())

    def test_physical_q_resume_tampering_and_log_system_import(self):
        base=self.relation_base();batch=self.root/'bounded'
        first=json.loads(self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
            '--physical-bound','512','--radius','8','--b-max','128','--q-min','17','--q-max','257',
            '--side','quartic','--jobs','3','--workers','2','--rows','1','--large-primes','2',
            '--large-prime-bound','100000','--cofactor-work','1000','--frobenius-q').stdout)
        self.assertEqual(first['rows'],3)
        prefixes={p.name:(p/'relations.bin').read_bytes() for p in (batch/'jobs').iterdir()}
        moved=self.root/'moved bounded';batch.rename(moved);base.unlink();(self.root/'polynomial.json').unlink()
        self.call('sieve','collect-batch','--directory',moved,'--workers','3','--rows','1000000')
        status=json.loads(self.call('sieve','batch-status',moved).stdout)
        self.assertTrue(status['journals_verified']);self.assertEqual(status['finished_jobs'],3)
        self.assertEqual(audit_q_selection(moved,17,257,3,True)['plan_sha256'],status['plan_sha256'])
        before={p.name:(p/'relations.bin').read_bytes() for p in (moved/'jobs').iterdir()}
        for name,raw in before.items():
            self.assertTrue(raw.startswith(prefixes[name]));audit_relations(moved/'jobs'/name)
        path=moved/'batch.json';raw=path.read_bytes()
        for kind in ('lower','upper','missing-end','missing-bound','zero','excess','schema','seed'):
            changed=json.loads(raw)
            if kind=='lower':changed['q_b_max'][0]-=1
            elif kind=='upper':changed['q_b_max'][0]+=1
            elif kind=='missing-end':changed['q_b_max'].pop()
            elif kind=='missing-bound':changed.pop('physical_bound')
            elif kind=='zero':changed['physical_bound']=0
            elif kind=='excess':changed['physical_bound']=1000001
            elif kind=='schema':changed['schema']='ecdlp-participant/sieve-batch/v3'
            else:changed['template'].pop('cofactor_seed')
            path.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','batch-status',moved,ok=False)
            self.call('sieve','collect-batch','--directory',moved,ok=False)
            with self.assertRaises(ValueError):audit_q_selection(moved,17,257,3,True)
            for name,original in before.items():self.assertEqual((moved/'jobs'/name/'relations.bin').read_bytes(),original)
        path.write_bytes(raw)
        self.call('sieve','collect-batch','--directory',moved,'--physical-bound','512',ok=False)
        manifest=moved/'jobs/000000/manifest.json';original=manifest.read_bytes();changed=json.loads(original)
        changed['b_max']-=1;manifest.write_text(json.dumps(changed),encoding='utf-8')
        self.call('sieve','batch-status',moved,ok=False)
        output=self.root/'rejected-system'
        self.call('sieve','build-log-system','--batch',moved,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
            '--directory',output,ok=False)
        self.assertFalse(output.exists());manifest.write_bytes(original)
        self.call('sieve','build-log-system','--batch',moved,'--compact-sources','--coalesce-sources',
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',self.root/'system')
        self.assertTrue(audit_log_system(self.root/'system')['valid'])

    def test_physical_q_invalid_bounds_modes_and_empty_selection_do_not_publish(self):
        base=self.relation_base()
        for index,extra in enumerate((['--physical-bound','0'],['--physical-bound','1000001'],
            ['--physical-bound','64','--grid'],['--physical-bound','64','--adaptive-q','--quadratic-root'],
            ['--physical-bound','64','--quadratic-root','--frobenius-q'],
            ['--physical-bound','1','--radius','1000000'])):
            batch=self.root/f'invalid-physical-{index}'
            self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,*extra,ok=False)
            self.assertFalse((batch/'batch.json').exists())

    def test_selected_field_unit_witness_replays_expanded_polynomial_and_full_divisor(self):
        path=ROOT/'fixtures/sieve-unit-class-ss128-selected.json'
        self.call('sieve','verify-unit-class',path)
        proof=json.loads(path.read_text(encoding='utf-8'))
        checked=audit_unit_class(proof)
        self.assertTrue(checked['valid'])
        self.assertEqual(checked['terms'],9296)
        self.assertEqual(proof['source']['manifest']['factor_base']['polynomial'],
                         json.loads((ROOT/'fixtures/sieve-fp2-ss128-selected.json').read_text(encoding='utf-8')))
        self.assertEqual(proof['quadratic_full_vector'][1],'1')
        self.assertFalse(proof['complete_nfs'])

    def test_polynomial_search_replays_candidates_and_accepts_their_arithmetic(self):
        for curve in ('ss-36','ss-52','ss-128','ss-192','ss-256'):
            out=self.root/(curve+'-search.json');report=self.root/(curve+'-scores.json')
            options=['sieve','search-fp2','--curve',curve,'--search-radius','2','--prime-bound','31',
                     '--sample-radius','1024','--samples','64','--out',out,'--report',report]
            status=json.loads(self.call(*options).stdout)
            data=json.loads(report.read_text(encoding='utf-8'));chosen=json.loads(out.read_text(encoding='utf-8'))
            self.assertEqual(audit_polynomial_search(data,chosen)['selected_sha256'],status['selected_sha256'])
            before=(out.read_bytes(),report.read_bytes())
            self.call(*options,ok=False)
            self.assertEqual(before,(out.read_bytes(),report.read_bytes()))
            repeat_out=self.root/(curve+'-repeat.json');repeat_report=self.root/(curve+'-repeat-scores.json')
            self.call(*options[:-4],'--out',repeat_out,'--report',repeat_report)
            self.assertEqual(before,(repeat_out.read_bytes(),repeat_report.read_bytes()))
            alternate=next(c['polynomial'] for c in data['candidates'] if c['polynomial']['schema'].endswith('/v2'))
            path=self.root/(curve+'-alternate.json');path.write_text(json.dumps(alternate),encoding='utf-8')
            self.call('sieve','verify-fp2',path)
            base=self.root/(curve+'-alternate-base.json')
            self.call('sieve','build-factor-base','--polynomial',path,'--bound','101','--out',base)
            self.assertTrue(audit_factor_base(json.loads(base.read_text(encoding='utf-8')),brute_force=True)['valid'])
            maps=self.root/(curve+'-alternate-maps.json')
            self.call('sieve','schirokauer','--polynomial',path,'--coefficients=1,-2','--out',maps)
            self.assertTrue(audit_schirokauer(json.loads(maps.read_text(encoding='utf-8')))['valid'])
            if curve=='ss-36':
                for name,command,auditor in [('sieve-field-target-ss36.json','verify-field-target',audit_field_target),
                                             ('sieve-curve-target-ss36.json','verify-curve-target',audit_curve_target)]:
                    proof=json.loads((ROOT/'fixtures'/name).read_text(encoding='utf-8'));proof['polynomial']=alternate
                    proof_path=self.root/('alternate-'+name);proof_path.write_text(json.dumps(proof),encoding='utf-8')
                    self.call('sieve',command,proof_path)
                    self.assertTrue(auditor(proof)['valid'])

    def test_ss256_wide_polynomial_reaches_verified_field_setup(self):
        out=self.root/'ss256-wide.json';report=self.root/'ss256-wide-report.json'
        options=['sieve','search-fp2','--curve','ss-256','--search-radius','4',
                 '--prime-bound','31','--sample-radius','1024','--samples','64',
                 '--seed','17','--out',out,'--report',report]
        status=json.loads(self.call(*options).stdout)
        data=json.loads(report.read_text(encoding='utf-8'))
        chosen=json.loads(out.read_text(encoding='utf-8'))
        self.assertEqual((status['candidates'],len(data['candidates'])),(24,24))
        self.assertEqual(sum(c['polynomial']['schema'].endswith('/v3') for c in data['candidates']),22)
        self.assertTrue(chosen['schema'].endswith('/v3'))
        self.assertEqual(audit_polynomial_search(data,chosen)['selected_sha256'],status['selected_sha256'])
        self.call('sieve','verify-fp2',out)
        base=self.root/'ss256-wide-base.json'
        self.call('sieve','build-factor-base','--polynomial',out,'--bound','101','--out',base)
        self.assertTrue(audit_factor_base(json.loads(base.read_text(encoding='utf-8')),brute_force=True)['valid'])
        maps=self.root/'ss256-wide-maps.json'
        self.call('sieve','schirokauer','--polynomial',out,'--coefficients=1,-2','--out',maps)
        self.assertTrue(audit_schirokauer(json.loads(maps.read_text(encoding='utf-8')))['valid'])
        relations=self.root/'ss256-wide-relations'
        collection=json.loads(self.call('sieve','collect-relations','--factor-base',base,
                                        '--directory',relations,'--radius','8','--b-max','8',
                                        '--large-primes','0','--seconds','30').stdout)
        self.assertEqual(collection['grid_points'],136)
        self.call('sieve','verify-relations',relations)
        mislabeled=json.loads(json.dumps(chosen))
        mislabeled['schema']='ecdlp-participant/sieve-fp2-polynomial/v2'
        mislabeled['method']='cyclotomic8-conjugation-lattice-v2'
        with self.assertRaises(ValueError):audit_polynomial(mislabeled)
        bad=self.root/'ss256-mislabeled.json';bad.write_text(json.dumps(mislabeled),encoding='utf-8')
        self.call('sieve','verify-fp2',bad,ok=False)

    def test_polynomial_search_refuses_tampering_incomplete_coverage_and_bad_cli_inputs(self):
        out=self.root/'search.json';report=self.root/'scores.json'
        common=['sieve','search-fp2','--search-radius','2','--prime-bound','31','--samples','64',
                '--out',out,'--report',report]
        self.call(*common)
        data=json.loads(report.read_text(encoding='utf-8'))
        for mutation in range(6):
            changed=json.loads(json.dumps(data))
            if mutation==0:changed['candidates'].pop()
            elif mutation==1:changed['candidates'][0]['score']+=1
            elif mutation==2:changed['candidates'][0]['alpha']+=1
            elif mutation==3:changed['selected_sha256']='0'*64
            elif mutation==4:changed['parameters']['sample_radius']=0
            else:changed['candidates'][0]['polynomial']['resultant']='1'
            with self.assertRaises(ValueError):audit_polynomial_search(changed)
        for option,value in [('--search-radius','0'),('--search-radius','17'),('--prime-bound','1'),
                             ('--sample-radius','0'),('--samples','63'),('--seconds','0'),('--curve','bn254')]:
            result=self.call('sieve','search-fp2','--out',self.root/'invalid.json',
                             '--report',self.root/'invalid-report.json',option,value,ok=False)
            self.assertNotEqual(result.returncode,0)
            self.assertFalse((self.root/'invalid.json').exists())
            self.assertFalse((self.root/'invalid-report.json').exists())
        same=self.root/'same.json'
        self.call('sieve','search-fp2','--out',same,'--report',same,ok=False)
        self.assertFalse(same.exists())

    def test_prepare_descent_refuses_an_orphan_answer_cache_before_loading_or_overwriting(self):
        directory=self.root/'orphan-cache'
        (directory/'field-results').mkdir(parents=True)
        marker=directory/'field-results'/'generator.json'
        marker.write_text('retained',encoding='utf-8')
        rejected=self.call('sieve','prepare-descent','--logs',self.root/'missing',
            '--factor-base',self.root/'missing-base','--directory',directory,ok=False)
        self.assertIn('workspace state already exists',rejected.stderr)
        self.assertFalse((directory/'forest.json').exists())
        self.assertEqual(marker.read_text(encoding='utf-8'),'retained')

    def test_shared_field_descent_cli_bounds_setup_flags_and_participant_requirements(self):
        directory=self.root/'shared-descent'
        for option,value in (('--max-nodes','1025'),('--max-depth','33'),('--radius','0'),
                             ('--large-primes','4'),('--rows-per-node','4097')):
            self.call('sieve','prepare-descent','--logs',self.root/'missing',
                      '--factor-base',self.root/'missing-base','--directory',directory,option,value,ok=False)
            self.assertFalse(directory.exists())
        for command in ('field-target','field-lift','curve-target'):
            self.assertIn('--descent-directory',self.call('sieve',command,'--help').stdout)
        self.assertIn('--sieve-descent',self.call('solve','--help').stdout)
        proof=self.root/'no-proof.json'
        rejected=self.call('solve','--handle','offline','--sieve-descent',directory,'--out',proof,ok=False)
        self.assertIn('--field-logs',rejected.stderr)
        self.assertFalse(proof.exists())
        recovered=ROOT/'fixtures/sieve-recursive-target-lift-ss36.json'
        self.call('sieve','verify-field-target',recovered)
        self.assertEqual(audit_field_target(json.loads(recovered.read_text(encoding='utf-8')))['logarithm'],'e4dc9453e')
        directory.mkdir()
        (directory/'forest.json').write_text('{}',encoding='utf-8')
        rejected=self.call('sieve','descend-ideal','--logs',self.root/'missing','--directory',directory,ok=False)
        self.assertIn('prepared field-descent workspace',rejected.stderr)
        self.assertFalse((directory/'plan.json').exists())
        self.assertEqual((directory/'forest.json').read_text(encoding='utf-8'),'{}')

    def test_large_ss_coordinate_preflight_covers_256_bits_before_exact_field_checks(self):
        wide='1'+'0'*63
        for command,option in (('field-target','--element'),('curve-target','--target')):
            out=self.root/(command+'.json')
            rejected=self.call('sieve',command,'--logs',self.root/'missing',option,f'{wide},1',
                               '--out',out,ok=False)
            self.assertNotIn('expected a canonical',rejected.stderr)
            self.assertNotIn('not reduced',rejected.stderr)
            self.assertFalse(out.exists())
            for invalid in ('1'+'0'*64,'0'+wide):
                rejected=self.call('sieve',command,'--logs',self.root/'missing',option,f'{invalid},1',
                                   '--out',out,ok=False)
                self.assertTrue('expected a canonical' in rejected.stderr or 'not reduced' in rejected.stderr)

    def test_recursive_descent_known_answer_rows_have_strictly_decreasing_dependencies(self):
        # Frontier logs are explicit test assumptions; runtime commands still
        # require a complete certified source/rank/residual bundle.
        from audit_log_extension import key, rebuild
        from audit_log_system import prepare_witness
        vector=json.loads((ROOT/'fixtures/sieve-recursive-descent-ss36.json').read_text())
        unit=json.loads((ROOT/'fixtures/sieve-unit-maps-ss-36.json').read_text())
        unit_data=prepare_witness(unit)
        ell=unit_data[0]
        polynomial,base_path=self.root/'polynomial.json',self.root/'base.json'
        self.call('sieve','select-fp2','--curve','ss-36','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,
                  '--bound',str(vector['factor_base_bound']),'--out',base_path)
        base=json.loads(base_path.read_text())
        logs={key(v['column']):int(v['logarithm'],16) for v in vector['known']}
        frontier=set(logs)
        depths={c:0 for c in logs}
        for node in vector['nodes']:
            manifest=dict(node['manifest'],factor_base=base)
            equations=rebuild(dict(manifest=manifest,rows=[node['row']]),unit_data)
            self.assertEqual(len(equations),1)
            terms,rhs=equations[0]
            target=key(node['column'])
            self.assertNotIn(target,logs)
            self.assertIn(target,terms)
            dependencies=[c for c in terms if c!=target]
            for c in dependencies:
                self.assertIn(c,logs)
                if c not in frontier:
                    self.assertIn(c[0],(0,1))
                    self.assertLess(c[1],target[1])
            computed=(rhs-sum(v*logs[c] for c,v in terms.items() if c!=target))*pow(terms[target],-1,ell)%ell
            self.assertEqual(computed,int(node['logarithm'],16))
            logs[target]=computed
            depths[target]=1+max((depths[c] for c in dependencies),default=0)
        self.assertEqual(len(logs)-len(frontier),21)
        self.assertEqual(max(depths.values()),7)
        self.assertEqual(logs[key(vector['target'])],int(vector['logarithm'],16))
        recovered=ROOT/'fixtures/sieve-recursive-lift-ss36.json'
        self.call('sieve','verify-field-target',recovered)
        checked=audit_field_target(json.loads(recovered.read_text()))
        self.assertEqual(checked['logarithm'],'9d1eccd2e')

    def test_recursive_descent_cli_limits_fail_before_creating_state(self):
        directory=self.root/'descent'
        for flag,value in (('--large-primes','4'),('--max-nodes','65'),('--max-depth','33'),
                           ('--rows-per-node','4097'),('--prime','1000000000001'),('--seconds','0')):
            self.call('sieve','descend-ideal','--logs',self.root/'missing','--directory',directory,
                      flag,value,ok=False)
            self.assertFalse(directory.exists())
        help=self.call('sieve','descend-ideal','--help').stdout
        for flag in ('--logs','--directory','--factor-base','--max-depth','--rows-per-node'):
            self.assertIn(flag,help)

    def test_adaptive_q_trims_before_collection_and_skips_before_the_job_cap(self):
        polynomial,base=self.root/'ss128.json',self.root/'ss128-base.json'
        self.call('sieve','select-fp2','--curve','ss-128','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','10000','--out',base)
        for first in (1,300):
            folders=[]
            for generated in (False,True):
                batch=self.root/f'adaptive-{first}-{generated}'
                result=self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                    '--quadratic-root','--adaptive-q','--quadratic-exceptions','--side','quadratic',
                    '--q-min','9901','--q-max','10000','--radius','255','--b-min',str(first),'--b-max','512',
                    '--jobs','4','--workers','2','--rows','1000000','--large-primes','0',
                    *(['--generate-q'] if generated else []))
                status=json.loads(result.stdout);self.assertEqual(status['finished_jobs'],4)
                checked=audit_q_selection(batch,9901,10000,4)
                self.assertEqual(checked['plan_sha256'],status['plan_sha256'])
                plan=json.loads((batch/'batch.json').read_text())
                if first==1:
                    self.assertEqual(plan['q_b_max'][:2],[267,267])
                    self.assertEqual(checked['trimmed_jobs'],2)
                else:
                    self.assertGreater(plan['ideals'][0]['prime'],9901)
                for child in (batch/'jobs').iterdir(): audit_relations(child)
                folders.append(batch)
            self.assertEqual((folders[0]/'batch.json').read_bytes(),(folders[1]/'batch.json').read_bytes())
            for i in range(4):
                rows=lambda directory:[r for f in relation_frames(directory) for r in f['rows']]
                child=folders[0]/'jobs'/f'{i:06}'
                self.assertEqual(rows(child),rows(folders[1]/'jobs'/f'{i:06}'))
                job=json.loads((child/'manifest.json').read_text());ideal=job['special_q']
                serial=self.root/f'serial-{first}-{i}'
                self.collect(serial,'--factor-base',base,'--quadratic-root','--quadratic-exceptions',
                    '--special-q-side','quadratic','--special-q',str(ideal['prime']),
                    '--special-q-root',str(ideal['root']),'--radius','255','--b-min',str(first),
                    '--b-max',str(job['b_max']),'--rows','1000000','--large-primes','0')
                self.assertEqual(rows(child),rows(serial))

    def test_adaptive_q_relocation_resume_and_canonical_end_tampering(self):
        base=self.relation_base();batch=self.root/'adaptive'
        self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,'--quadratic-root',
            '--adaptive-q','--q-min','9000','--q-max','10000','--radius','32','--b-max','1000000',
            '--jobs','3','--workers','2','--rows','1','--large-primes','2','--large-prime-bound','100000',
            '--cofactor-work','1000')
        first=json.loads(self.call('sieve','batch-status',batch).stdout)
        self.assertEqual(first['rows'],3)
        moved=self.root/'moved adaptive';batch.rename(moved);base.unlink()
        self.call('sieve','collect-batch','--directory',moved,'--workers','2','--rows','2')
        status=json.loads(self.call('sieve','batch-status',moved).stdout)
        self.assertEqual(status['rows'],9);self.assertTrue(status['journals_verified'])
        self.assertEqual(audit_q_selection(moved,9000,10000,3)['plan_sha256'],status['plan_sha256'])
        path=moved/'batch.json';raw=path.read_bytes()
        for kind in ('lower','upper','missing','schema','unshaped','seed'):
            changed=json.loads(raw)
            if kind=='lower':changed['q_b_max'][0]-=1
            elif kind=='upper':changed['q_b_max'][0]+=1
            elif kind=='missing':changed['q_b_max'].pop()
            elif kind=='schema':changed['schema']='ecdlp-participant/sieve-batch/v1'
            elif kind=='unshaped':changed['template']['quadratic_root']=False
            else:changed['template'].pop('cofactor_seed')
            path.write_text(json.dumps(changed))
            self.call('sieve','batch-status',moved,ok=False)
            self.call('sieve','collect-batch','--directory',moved,ok=False)
            with self.assertRaises(ValueError):audit_q_selection(moved,9000,10000,3)
        path.write_bytes(raw)
        self.call('sieve','collect-batch','--directory',moved,'--adaptive-q','--quadratic-root',ok=False)

    def test_adaptive_q_conflicts_and_empty_fitting_selection_do_not_publish_a_plan(self):
        base=self.relation_base()
        cases=[['--adaptive-q'],['--adaptive-q','--quadratic-root','--grid'],
               ['--adaptive-q','--quadratic-root','--frobenius-q'],
               ['--adaptive-q','--quadratic-root','--radius','1000000','--b-max','2']]
        for index,extra in enumerate(cases):
            directory=self.root/f'bad-adaptive-{index}'
            self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,
                      '--q-min','9901','--q-max','10000','--large-primes','0',*extra,ok=False)
            self.assertFalse((directory/'batch.json').exists())

    def test_adaptive_q_wide_ideals_have_independently_maximal_small_strips(self):
        base=self.relation_base();lo,hi=34359738460,34359739460
        for side in ('quartic','quadratic'):
            directory=self.root/f'adaptive-wide-{side}'
            result=self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,
                '--generate-q','--quadratic-root','--adaptive-q','--q-min',str(lo),'--q-max',str(hi),
                '--side',side,'--jobs','4','--radius','1','--b-max','64','--large-primes','2',
                '--large-prime-bound','50000000000','--cofactor-work','1000','--workers','2')
            status=json.loads(result.stdout);self.assertEqual(status['finished_jobs'],4)
            checked=audit_q_selection(directory,lo,hi,4)
            self.assertEqual(checked['trimmed_jobs'],4)
            self.assertEqual(checked['plan_sha256'],status['plan_sha256'])
            for child in (directory/'jobs').iterdir():audit_relations(child)

    def test_grid_bands_match_serial_collection_and_resume_after_relocation(self):
        base=self.relation_base();serial=self.root/'serial'
        common=['--factor-base',base,'--radius','32','--b-min','7','--b-max','64','--large-primes','0','--quadratic-exceptions']
        self.collect(serial,*common)
        reference=[r for f in relation_frames(serial) for r in f['rows']]
        batch=self.root/'grid'
        self.call('sieve','collect-batch','--grid','--directory',batch,*common,'--jobs','7','--workers','3','--rows','1')
        self.call('sieve','collect-batch','--directory',batch,'--b-min','7',ok=False)
        relocated=self.root/'moved grid';batch.rename(relocated)
        base.unlink();(self.root/'polynomial.json').unlink()
        self.call('sieve','collect-batch','--directory',relocated,'--workers','4','--rows','1000000')
        status=json.loads(self.call('sieve','batch-status',relocated).stdout)
        self.assertEqual(status['finished_jobs'],7);self.assertTrue(status['journals_verified'])
        checked=audit_grid_batch(relocated)
        self.assertEqual(checked['planned_grid_points'],65*58)
        self.assertEqual(checked['plan_sha256'],status['plan_sha256'])
        self.assertEqual(checked['independently_verified_rows'],len(reference))
        rows=[r for child in sorted((relocated/'jobs').iterdir()) for f in relation_frames(child) for r in f['rows']]
        physical=lambda items:sorted(({k:v for k,v in r.items() if k!='index'} for r in items),key=lambda r:(r['b'],r['a']))
        self.assertEqual(physical(rows),physical(reference))
        for name,extra in [('serial-system',['--relations',serial]),('grid-system',['--batch',relocated])]:
            self.call('sieve','build-log-system',*extra,'--compact-sources','--coalesce-sources',
                '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',self.root/name)
            self.assertTrue(audit_log_system(self.root/name)['valid'])
            source=json.loads((self.root/name/'source.json').read_text())
            for item in source['sources']:self.assertNotIn('b_min',item['manifest'])
        self.assertEqual(self.named_equations(self.root/'serial-system'),self.named_equations(self.root/'grid-system'))
        # A range belongs to the manifest identity, independently of valid norms.
        path=next((relocated/'jobs').glob('*/manifest.json'));raw=path.read_bytes();changed=json.loads(raw)
        changed['b_min']+=1;path.write_text(json.dumps(changed))
        self.call('sieve','batch-status',relocated,ok=False)
        self.call('sieve','collect-batch','--directory',relocated,ok=False)
        with self.assertRaises(ValueError):audit_grid_batch(relocated)
        path.write_bytes(raw)

    def test_grid_bands_reject_gaps_overlap_mode_changes_and_conflicting_options(self):
        base=self.relation_base();directory=self.root/'grid'
        self.call('sieve','collect-batch','--grid','--directory',directory,'--factor-base',base,
            '--radius','16','--b-max','32','--jobs','3','--workers','2','--large-primes','0')
        path=directory/'batch.json';raw=path.read_bytes()
        for kind in ['gap','overlap','reorder','empty','schema']:
            plan=json.loads(raw)
            if kind=='gap':plan['row_bands'][0][0]+=1
            elif kind=='overlap':plan['row_bands'][1][0]-=1
            elif kind=='reorder':plan['row_bands'].reverse()
            elif kind=='empty':plan['row_bands']=[]
            else:plan['schema']='ecdlp-participant/sieve-batch/v1'
            path.write_text(json.dumps(plan))
            self.call('sieve','batch-status',directory,ok=False)
            with self.assertRaises(ValueError):audit_grid_batch(directory)
        path.write_bytes(raw)
        for i,extra in enumerate([['--side','quadratic'],['--q-min','3'],['--frobenius-q'],['--b-min','33','--b-max','32']]):
            out=self.root/f'invalid-{i}'
            self.call('sieve','collect-batch','--grid','--directory',out,'--factor-base',base,*extra,ok=False)
            self.assertFalse((out/'batch.json').exists())

    def test_stopped_grid_import_skips_unstarted_band_directories(self):
        base=self.relation_base();batch=self.root/'partial-grid'
        self.call('sieve','collect-batch','--grid','--directory',batch,'--factor-base',base,
            '--radius','10000','--b-max','10000','--jobs','8','--workers','1','--large-primes','0',
            '--seconds','1','--rows','1000000')
        status=json.loads(self.call('sieve','batch-status',batch).stdout)
        missing=[p for p in (batch/'jobs').iterdir() if not (p/'manifest.json').exists()]
        self.assertTrue(missing);self.assertGreater(status['rows'],0)
        output=self.root/'partial-core'
        self.call('sieve','filter-relations','--batch',batch,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                  '--core-bound','10000','--directory',output)
        self.assertTrue(audit_log_system(output)['valid'])
        (missing[0]/'relations.bin').write_bytes(b'journal-without-manifest')
        rejected=self.root/'invalid-core'
        self.call('sieve','filter-relations','--batch',batch,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                  '--core-bound','10000','--directory',rejected,ok=False)
        self.assertFalse(rejected.exists())

    def test_standalone_row_ranges_preserve_shaped_and_lattice_rows(self):
        base=self.relation_base()
        q=['--special-q-side','quadratic','--special-q','101','--special-q-root','73']
        for index,extra in enumerate([['--quadratic-root'],q,[*q,'--quadratic-root']]):
            whole=self.root/f'whole-{index}';band=self.root/f'band-{index}'
            common=['--factor-base',base,'--radius','16','--large-primes','0','--quadratic-exceptions',*extra]
            self.collect(whole,*common,'--b-max','32')
            self.collect(band,*common,'--b-min','13','--b-max','24')
            expected=[r for f in relation_frames(whole) for r in f['rows'] if 13<=r['index']//33+1<=24]
            actual=[r for f in relation_frames(band) for r in f['rows']]
            self.assertTrue(actual)
            mathematical=lambda rows:sorted(json.dumps({k:v for k,v in r.items() if k!='index'},sort_keys=True) for r in rows)
            self.assertEqual(mathematical(actual),mathematical(expected))
            before=(band/'relations.bin').read_bytes()
            self.collect(band)
            self.assertEqual((band/'relations.bin').read_bytes(),before)

    def test_quadratic_exceptions_add_verified_rows_and_reject_branch_forgery(self):
        base=self.relation_base(); ordinary=self.root/'ordinary'; extended=self.root/'exceptional'
        args=['--factor-base',base,'--radius','32','--b-max','32','--large-primes','0']
        self.collect(ordinary,*args)
        self.collect(extended,*args,'--quadratic-exceptions')
        old_rows=[r for frame in relation_frames(ordinary) for r in frame['rows']]
        rows=[r for frame in relation_frames(extended) for r in frame['rows']]
        positions=lambda items:{(r['a'],r['b']) for r in items}
        self.assertLess(positions(old_rows),positions(rows))
        manifest=json.loads((extended/'manifest.json').read_text())
        self.assertEqual(manifest['quadratic_exceptions'],'maximal-order-anti-v1')
        self.assertTrue(any(math.gcd(r['b'],int(manifest['quadratic_denominator']['norm']))>1 for r in rows))
        self.call('sieve','verify-relations',extended)
        self.assertEqual(audit_relations(extended)['rows'],len(rows))
        common=['--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json']
        output=self.root/'system'
        self.call('sieve','build-log-system','--relations',extended,*common,'--directory',output)
        self.call('sieve','verify-log-system',output)
        self.assertTrue(audit_log_system(output)['valid'])
        context=json.loads((output/'log-context.json').read_text())
        self.assertEqual(context['method'],'phi8-frobenius-anti-log/v2')
        self.assertTrue(any(c['kind']=='quadratic-exceptional' for c in context['columns']))
        source=json.loads((output/'source.json').read_text()); forged=self.root/'forged.json'
        changed=json.loads(json.dumps(source))
        exceptions={e['prime'] for e in manifest['factor_base']['sides'][1]['exceptional']}
        power=next(p for r in changed['rows'] for p in r['powers'][1] if p['prime'] in exceptions)
        power['root']=power['prime'] if power['root']==0 else 0
        with self.assertRaises(ValueError):
            for row in changed['rows']:audit_row(row,prepare_relations(changed['manifest']))
        forged.write_text(json.dumps(changed))
        rejected=self.root/'rejected'
        self.call('sieve','build-log-system','--snapshots',forged,*common,'--directory',rejected,ok=False)
        self.assertFalse(rejected.exists())
        changed=json.loads(json.dumps(source));changed['manifest'].pop('quadratic_exceptions')
        forged.write_text(json.dumps(changed))
        self.call('sieve','build-log-system','--snapshots',forged,*common,'--directory',rejected,ok=False)
        self.assertFalse(rejected.exists())
        # The old complete-divisor unit witness method cannot reinterpret anti-only tags.
        self.call('sieve','unit-class','--relations',extended,'--out',self.root/'bad-unit.json',ok=False)
        self.assertFalse((self.root/'bad-unit.json').exists())
        merged=self.root/'merged';filtered=self.root/'filtered'
        shared=['--relations',ordinary,extended,*common]
        self.call('sieve','build-log-system',*shared,'--compact-sources','--coalesce-sources','--directory',merged)
        self.call('sieve','filter-relations',*shared,'--core-bound','10000','--directory',filtered)
        self.assertEqual(self.named_equations(output),self.named_equations(merged))
        self.assertEqual(self.named_equations(output),self.named_equations(filtered))
        self.assertTrue(audit_log_system(merged)['valid']);self.assertTrue(audit_log_system(filtered)['valid'])
        tiny=self.root/'base13.json'
        self.call('sieve','build-factor-base','--polynomial',self.root/'polynomial.json','--bound','13','--out',tiny)
        dynamic=self.root/'dynamic'
        self.collect(dynamic,'--factor-base',tiny,'--radius','1','--b-max','1','--quadratic-exceptions',
                     '--large-primes','1','--large-prime-bound','1000')
        row=next(r for f in relation_frames(dynamic) for r in f['rows'] if (r['a'],r['b'])==(0,1))
        self.assertIn(dict(prime=701,root=0,exponent=1),row['powers'][1])

    def test_quadratic_exceptions_selective_sieving_and_batch_resume(self):
        base=self.relation_base();reference=None
        for first in (None,'quartic','quadratic'):
            folder=self.root/str(first)
            args=['--factor-base',base,'--radius','32','--b-max','32','--large-primes','0','--quadratic-exceptions']
            if first:args+=['--sieve-first',first]
            self.collect(folder,*args)
            rows=[r for frame in relation_frames(folder) for r in frame['rows']]
            if reference is None:reference=rows
            self.assertEqual(reference,rows)
        batch=self.root/'batch'
        first=json.loads(self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
            '--quadratic-exceptions','--quadratic-root','--q-min','101','--q-max','257','--jobs','4',
            '--radius','16','--b-max','32','--large-primes','0','--workers','2','--rows','1').stdout)
        self.assertEqual(first['rows'],4)
        self.call('sieve','collect-batch','--directory',batch,'--quadratic-exceptions',ok=False)
        self.call('sieve','collect-batch','--directory',batch,'--workers','2')
        status=json.loads(self.call('sieve','batch-status',batch).stdout)
        self.assertTrue(status['journals_verified']);self.assertEqual(status['finished_jobs'],4)
        self.assertTrue(audit_q_selection(batch,101,257,4)['valid'])
        for child in sorted((batch/'jobs').iterdir()):
            self.assertGreater(audit_relations(child)['rows'],0)
        output=self.root/'batch-system'
        self.call('sieve','build-log-system','--batch',batch,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                  '--directory',output)
        self.assertTrue(audit_log_system(output)['valid'])

    def stream_fixture(self):
        base=self.relation_base();journal=self.root/'stream-relations'
        self.collect(journal,'--factor-base',base,'--radius','64','--b-max','64',
                     '--large-primes','2','--large-prime-bound','100000','--cofactor-work','100000')
        original=self.root/'stream-original'
        self.call('sieve','build-log-system','--relations',journal,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',original)
        return original

    def named_equations(self, directory):
        system=json.loads((directory/'system.json').read_text())
        context=json.loads((directory/'log-context.json').read_text())
        return {json.dumps([[(context['columns'][c],v) for c,v in row],rhs],sort_keys=True)
                for row,rhs in zip(system['rows'],system['rhs'])}

    def test_stream_filter_matches_legacy_core_across_journals_batches_and_snapshots(self):
        original=self.stream_fixture();journal=self.root/'stream-relations';batch=self.root/'stream-batch'
        self.call('sieve','collect-batch','--directory',batch,'--factor-base',self.root/'base.json',
                  '--side','quadratic','--q-min','101','--q-max','257','--jobs','4','--radius','16','--b-max','32',
                  '--large-primes','2','--large-prime-bound','100000','--cofactor-work','100000','--workers','2','--rows','2')
        shared=['--relations',journal,'--batch',batch,'--snapshots',original/'source.json',
                '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--core-bound','10000']
        expected=self.root/'legacy-core';actual=self.root/'stream-core'
        self.call('sieve','build-log-system',*shared,'--compact-sources','--coalesce-sources','--prune-singletons','--directory',expected)
        result=json.loads(self.call('sieve','filter-relations',*shared,'--directory',actual).stdout)
        self.assertEqual(self.named_equations(actual),self.named_equations(expected))
        self.assertGreater(result['stream_filter']['duplicate_equations'],0)
        self.assertGreater(result['stream_filter']['discarded_equations'],0)
        self.assertEqual(result['stream_filter']['retained_equations'],result['equations'])
        self.call('sieve','verify-log-system',actual);self.assertTrue(audit_log_system(actual)['valid'])
        before={p.name:p.read_bytes() for p in actual.iterdir()}
        self.call('sieve','filter-relations',*shared,'--directory',actual,ok=False)
        self.assertEqual(before,{p.name:p.read_bytes() for p in actual.iterdir()})
        manifest=next((batch/'jobs').glob('*/manifest.json'));raw=manifest.read_bytes()
        changed=json.loads(raw);changed['radius']+=1;manifest.write_text(json.dumps(changed))
        rejected=self.root/'changed-batch'
        self.call('sieve','filter-relations',*shared,'--directory',rejected,ok=False)
        self.assertFalse(rejected.exists());manifest.write_bytes(raw)
        damaged=journal/'relations.bin';raw=damaged.read_bytes();damaged.write_bytes(raw+b'\x01')
        rejected=self.root/'torn-stream'
        self.call('sieve','filter-relations',*shared,'--directory',rejected,ok=False)
        self.assertEqual(damaged.read_bytes(),raw+b'\x01');self.assertFalse(rejected.exists())
        self.assertFalse(list(self.root.glob('ecdlp-filter-*.tmp')))

    def test_stream_filter_rejects_limits_forgery_and_duplicate_created_cycles(self):
        original=self.stream_fixture();source=json.loads((original/'source.json').read_text())
        common=['--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--core-bound','10000']
        for option,value in [('--max-rows','1'),('--max-terms','1'),('--max-columns','1'),('--max-spool-bytes','4096')]:
            out=self.root/option[2:]
            self.call('sieve','filter-relations','--snapshots',original/'source.json',*common,option,value,'--directory',out,ok=False)
            self.assertFalse(out.exists());self.assertFalse(list(self.root.glob('ecdlp-filter-*.tmp')))
        singleton=next(r for r in source['rows'] if any(p['prime']>10000 for side in r['powers'] for p in side))
        source['rows']=[singleton];path=self.root/'singleton-stream.json';path.write_text(json.dumps(source))
        out=self.root/'fake-cycle'
        result=self.call('sieve','filter-relations','--snapshots',path,path,*common,'--directory',out,ok=False)
        self.assertIn('no equations remain',result.stderr);self.assertFalse(out.exists())
        valid=self.root/'valid-singleton-stream.json';valid.write_bytes(path.read_bytes())
        singleton['forms'][1]=str(int(singleton['forms'][1])+1);path.write_text(json.dumps(source))
        self.call('sieve','filter-relations','--snapshots',valid,path,*common,'--directory',out,ok=False)
        self.assertFalse(out.exists());self.assertFalse(list(self.root.glob('ecdlp-filter-*.tmp')))
        manifest=dict(source['manifest']);base=manifest['factor_base'];manifest['factor_base']=1
        path.write_text(json.dumps(dict(schema='ecdlp-participant/sieve-relation-sources/v2',factor_bases=[base,base],
                                       sources=[dict(manifest=manifest,rows=source['rows'])])))
        self.call('sieve','filter-relations','--snapshots',path,*common,'--directory',out,ok=False)
        self.assertFalse(out.exists())

    def test_stream_filter_crosses_raw_row_and_source_caps_without_skipping_verification(self):
        original=self.stream_fixture();source=json.loads((original/'source.json').read_text())
        smooth=next(r for r in source['rows'] if all(p['prime']<=10000 for side in r['powers'] for p in side))
        rows=sorted([smooth]+[r for r in source['rows'] if r['index']!=smooth['index']][:24],key=lambda r:r['index'])
        self.assertEqual(len(rows),25)
        manifest=dict(source['manifest']);base=manifest['factor_base'];manifest['factor_base']=0
        full=self.root/'large-stream-input.json'
        full.write_text(json.dumps(dict(schema='ecdlp-participant/sieve-relation-sources/v2',factor_bases=[base],
                                       sources=[dict(manifest=manifest,rows=rows) for _ in range(4096)]),separators=(',',':')))
        common=['--snapshots',full,full,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--core-bound','10000']
        legacy=self.root/'raw-capped'
        self.call('sieve','build-log-system',*common,'--compact-sources','--coalesce-sources','--prune-singletons',
                  '--directory',legacy,ok=False,timeout=180)
        self.assertFalse(legacy.exists())
        out=self.root/'large-stream-core'
        result=json.loads(self.call('sieve','filter-relations',*common,'--directory',out,'--seconds','180',timeout=180).stdout)
        stats=result['stream_filter'];self.assertEqual(stats['input_rows'],204800);self.assertEqual(stats['input_sources'],8192)
        self.assertLessEqual(stats['unique_equations'],25);self.assertGreater(stats['duplicate_equations'],200000)
        self.call('sieve','verify-log-system',out);self.assertTrue(audit_log_system(out)['valid'])
        self.assertFalse(list(self.root.glob('ecdlp-filter-*.tmp')))

    def test_coalescing_crosses_logical_source_cap_with_checked_physical_deduplication(self):
        original=self.core_fixture();source=json.loads((original/'source.json').read_text())
        single=dict(manifest=source['manifest'],rows=source['rows'][:1])
        one=self.root/'one.json';one.write_text(json.dumps(single))
        manifest=dict(source['manifest']);base=manifest['factor_base'];manifest['factor_base']=0
        full=self.root/'4096-sources.json'
        full.write_text(json.dumps(dict(schema='ecdlp-participant/sieve-relation-sources/v2',factor_bases=[base],
            sources=[dict(manifest=manifest,rows=source['rows'][:1]) for _ in range(4096)])))
        reference=self.root/'ordinary-cap'
        self.call('sieve','build-log-system','--compact-sources','--snapshots',full,one,
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',reference,ok=False)
        self.assertFalse(reference.exists())
        out=self.root/'coalesced-cap'
        result=json.loads(self.call('sieve','build-log-system','--compact-sources','--coalesce-sources',
            '--snapshots',full,one,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out).stdout)
        stats=result['coalescing']
        self.assertEqual((stats['input_sources'],stats['input_source_rows'],stats['duplicate_physical_rows'],
            stats['retained_source_rows'],stats['output_sources']),(4097,4097,4096,1,1))
        self.call('sieve','verify-log-system',out);self.assertTrue(audit_log_system(out)['valid'])
        missing=self.root/'missing-compact'
        self.call('sieve','build-log-system','--coalesce-sources','--snapshots',one,
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',missing,ok=False)
        self.assertFalse(missing.exists())

    def test_coalescing_mixed_regions_preserves_equations_and_replays_idempotently(self):
        base=self.relation_base();rect=self.root/'rect';root=self.root/'strip';special=self.root/'special'
        self.collect(rect,'--factor-base',base,'--radius','16','--b-max','16')
        self.collect(root,'--factor-base',base,'--quadratic-root','--radius','16','--b-max','16',
            '--large-primes','1','--large-prime-bound','100000','--cofactor-work','10000')
        catalog=json.loads(base.read_text());entry=next(e for e in catalog['sides'][1]['ordinary'] if e['prime']>100)
        self.collect(special,'--factor-base',base,'--special-q-side','quadratic','--special-q',entry['prime'],
            '--special-q-root',entry['roots'][0],'--radius','16','--b-max','16',
            '--large-primes','2','--large-prime-bound','1000000','--cofactor-work','20000')
        original=self.root/'mixed-original'
        self.call('sieve','build-log-system','--compact-sources','--relations',rect,root,special,
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',original)
        wire=json.loads((original/'source.json').read_text());all_rows=[r for s in wire['sources'] for r in s['rows']]
        positions={(r['b'],r['a']) for r in all_rows}
        out=self.root/'mixed-coalesced'
        status=json.loads(self.call('sieve','build-log-system','--compact-sources','--coalesce-sources',
            '--relations',rect,root,special,'--snapshots',original/'source.json',
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out).stdout)
        self.assertEqual(status['coalescing']['input_source_rows'],2*len(all_rows))
        self.assertEqual(status['coalescing']['retained_source_rows'],len(positions))
        merged=json.loads((out/'source.json').read_text());self.assertEqual(len(merged['sources']),1)
        item=merged['sources'][0];manifest=item['manifest'];rows=item['rows']
        self.assertNotIn('special_q',manifest);self.assertNotIn('quadratic_root',manifest);self.assertNotIn('cofactor_seed',manifest)
        self.assertEqual(manifest['large_primes'],dict(bound=1000000,max_per_side=2,cofactor_work=20000))
        self.assertEqual([(r['b'],r['a']) for r in rows],sorted(positions))
        for row in rows:self.assertEqual(row['index'],(row['b']-1)*(2*manifest['radius']+1)+row['a']+manifest['radius'])
        self.assertTrue(any(r['index']!=(r['b']-1)*(2*manifest['radius']+1)+r['a']+manifest['radius'] for r in all_rows))
        def named(directory):
            s=json.loads((directory/'system.json').read_text());c=json.loads((directory/'log-context.json').read_text())
            return {json.dumps(dict(terms=[(c['columns'][k],v) for k,v in row],rhs=rhs),sort_keys=True) for row,rhs in zip(s['rows'],s['rhs'])}
        self.assertEqual(named(original),named(out))
        self.call('sieve','verify-log-system',out);self.assertTrue(audit_log_system(out)['valid'])
        replay=self.root/'mixed-replayed'
        self.call('sieve','build-log-system','--compact-sources','--coalesce-sources','--snapshots',out/'source.json',
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',replay)
        for name in ['source.json','system.json','log-context.json']:self.assertEqual((out/name).read_bytes(),(replay/name).read_bytes())
        pruned=self.root/'mixed-pruned'
        self.call('sieve','build-log-system','--compact-sources','--coalesce-sources','--prune-singletons',
            '--snapshots',original/'source.json','--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',pruned)
        self.call('sieve','verify-log-system',pruned);self.assertTrue(audit_log_system(pruned)['valid'])

    def test_coalescing_refuses_forged_original_positions_and_duplicate_mathematics(self):
        original=self.core_fixture();raw=(original/'source.json').read_bytes()
        for kind in ['position','norm','map']:
            source=json.loads(raw)
            if kind=='position':source['rows'][0]['index']+=1
            elif kind=='norm':source['rows'][0]['forms'][0]='0'
            else:source['rows'][0]['full_maps'][0][0]='1' if source['rows'][0]['full_maps'][0][0]=='0' else '0'
            bad=self.root/(kind+'.json');bad.write_text(json.dumps(source));out=self.root/('bad-'+kind)
            self.call('sieve','build-log-system','--compact-sources','--coalesce-sources',
                '--snapshots',original/'source.json',bad,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                '--directory',out,ok=False)
            self.assertFalse(out.exists());self.assertEqual((original/'source.json').read_bytes(),raw)

    def test_quadratic_root_strip_has_exact_coverage_and_portable_replay(self):
        base=self.relation_base();directory=self.root/'root-strip'
        first=self.collect(directory,'--factor-base',base,'--quadratic-root','--radius','16','--b-max','48','--rows','1')
        self.assertEqual(first['rows'],1)
        raw=(directory/'relations.bin').read_bytes();(directory/'relations.bin').write_bytes(raw+bytes([0,1,0,0])+b'torn')
        self.collect(directory,'--quadratic-root',ok=False)
        status=self.collect(directory)
        self.assertTrue(status['grid_finished']);self.assertEqual(audit_relations(directory)['rows'],status['rows'])
        self.call('sieve','verify-relations',directory)
        manifest=json.loads((directory/'manifest.json').read_text());self.assertIs(manifest['quadratic_root'],True)
        g=list(map(int,manifest['factor_base']['polynomial']['g']));v,u=g[2],g[1]
        # High precision decimal arithmetic is independent of the collector's
        # integer-square-root implementation. Check the complete small grid.
        with decimal.localcontext() as context:
            context.prec=100
            discriminant=decimal.Decimal(u*u-4*g[0]*v).sqrt()
            roots=[(decimal.Decimal(u)+sign*discriminant)/(2*v) for sign in [-1,1]]
            root=min(roots,key=abs)
            slope=int((root*2**32).to_integral_value(rounding=decimal.ROUND_FLOOR))
        primes=sorted({entry['prime'] for side in manifest['factor_base']['sides'] for entry in side['ordinary']})
        expected=[]
        def smooth(n):
            for q in primes:
                while n and n%q==0:n//=q
            return n==1
        for j in range(1,49):
            center=slope*j//2**32
            for offset in range(-16,17):
                a,b=center+offset,j
                qnorm=abs(v*a*a-u*a*b+g[0]*b*b)
                if math.gcd(a,b)!=1 or math.gcd(b,v)!=1 or math.gcd(qnorm,v*(u*u-4*g[0]*v))!=1:continue
                if smooth((a**4+b**4)//(2 if a%2 and b%2 else 1)) and smooth(qnorm):
                    expected.append(((j-1)*33+offset+16,a,b))
        rows=[r for frame in relation_frames(directory) for r in frame['rows']]
        self.assertEqual([(r['index'],r['a'],r['b']) for r in rows],expected)
        out=self.root/'root-equations'
        self.call('sieve','build-log-system','--relations',directory,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out)
        self.assertTrue(audit_log_system(out)['valid']);self.call('sieve','verify-log-system',out)
        # A rechecksummed manifest change must fail position reconstruction.
        source=json.loads((out/'source.json').read_text());source['manifest'].pop('quadratic_root')
        bad=self.root/'bad-root-source.json';bad.write_text(json.dumps(source))
        self.call('sieve','build-log-system','--snapshots',bad,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                  '--directory',self.root/'forged-root-equations',ok=False)

    def test_root_strip_batches_replay_selection_and_refuse_unproved_symmetry(self):
        base=self.relation_base();batch=self.root/'root-batch'
        status=json.loads(self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
            '--quadratic-root','--generate-q','--side','quadratic','--q-min','101','--q-max','257',
            '--jobs','8','--radius','16','--b-max','32','--large-primes','2','--large-prime-bound','100000',
            '--norm-cofactor-seeds','--workers','2','--rows','1').stdout)
        self.assertEqual(status['planned_jobs'],8)
        self.assertTrue(audit_q_selection(batch,101,257,8)['valid'])
        resumed=json.loads(self.call('sieve','collect-batch','--directory',batch,'--workers','2').stdout)
        self.assertEqual(resumed['finished_jobs'],8)
        native=json.loads(self.call('sieve','batch-status',batch).stdout);self.assertTrue(native['journals_verified'])
        for child in (batch/'jobs').iterdir():audit_relations(child)
        out=self.root/'root-batch-equations'
        self.call('sieve','build-log-system','--compact-sources','--batch',batch,
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out)
        self.assertTrue(audit_log_system(out)['valid']);self.call('sieve','verify-log-system',out)
        for extra in [['--quadratic-root'],['--frobenius-q','--quadratic-root']]:
            self.call('sieve','collect-batch','--directory',batch,*extra,ok=False)
        invalid=self.root/'unproved-symmetry'
        self.call('sieve','collect-batch','--directory',invalid,'--factor-base',base,
            '--frobenius-q','--quadratic-root',ok=False);self.assertFalse(invalid.exists())
        invalid=self.root/'oversized-strip'
        self.collect(invalid,'--factor-base',base,'--quadratic-root','--radius','1000000','--b-max','1000000',ok=False)
        self.assertFalse((invalid/'manifest.json').exists())

    def test_root_strip_wide_field_relations_have_independent_replay(self):
        for curve,bound,radius,bmax in [('ss-192',10000,64,64),('ss-256',1000000,512,8)]:
            base=self.wide_relation_base(curve,bound);directory=self.root/(curve+'-strip')
            status=self.collect(directory,'--factor-base',base,'--quadratic-root','--radius',radius,'--b-max',bmax,
                '--large-primes','2','--large-prime-bound','1000000000000','--cofactor-work','100000',
                '--sieve-first','quadratic','--rows','2')
            self.assertEqual(status['rows'],2);self.assertEqual(audit_relations(directory)['rows'],2)
            self.call('sieve','verify-relations',directory)

    def core_fixture(self):
        polynomial,base=self.root/'core-poly.json',self.root/'core-base.json'
        self.call('sieve','select-fp2','--curve','ss-36','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','1000','--out',base)
        journal=self.root/'core-relations'
        self.collect(journal,'--factor-base',base,'--radius','64','--b-max','64',
                     '--large-primes','2','--large-prime-bound','100000','--cofactor-work','100000')
        original=self.root/'original-core-equations'
        self.call('sieve','build-log-system','--relations',journal,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',original)
        return original

    def test_native_core_pruning_matches_independent_fixed_point_and_portable_replay(self):
        original=self.core_fixture()
        system=json.loads((original/'system.json').read_text(encoding='utf-8'))
        context=json.loads((original/'log-context.json').read_text(encoding='utf-8'))
        def equations(system,context,indices):
            return [([(context['columns'][c],v) for c,v in system['rows'][i]],system['rhs'][i]) for i in indices]
        for compact in [False,True]:
            for threshold in [1000,100]:
                live=list(range(len(system['rows'])))
                while True:
                    counts=[0]*system['columns']
                    for i in live:
                        for c,_ in system['rows'][i]:counts[c]+=1
                    remaining=[i for i in live if not any(context['columns'][c]['kind']=='ideal' and
                        context['columns'][c]['prime']>threshold and counts[c]==1 for c,_ in system['rows'][i])]
                    if len(remaining)==len(live):break
                    live=remaining
                out=self.root/('retained-'+str(threshold)+'-'+str(compact))
                extra=(['--compact-sources'] if compact else [])+([] if threshold==1000 else ['--core-bound',str(threshold)])
                result=self.call('sieve','build-log-system','--prune-singletons',*extra,
                                 '--snapshots',original/'source.json','--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                                 '--directory',out,ok=bool(live))
                if not live:self.assertFalse(out.exists());continue
                status=json.loads(result.stdout);stats=status['pruning']
                self.assertEqual(stats['retained_equations'],len(live));self.assertGreater(stats['discarded_equations'],0)
                self.assertEqual(stats['protected_prime_bound'],threshold)
                self.call('sieve','verify-log-system',out);self.assertTrue(audit_log_system(out)['valid'])
                actual=json.loads((out/'system.json').read_text(encoding='utf-8'));names=json.loads((out/'log-context.json').read_text(encoding='utf-8'))
                self.assertEqual(equations(actual,names,range(len(actual['rows']))),equations(system,context,live))
                replay=self.root/('replayed-'+str(threshold)+'-'+str(compact))
                self.call('sieve','build-log-system',*(['--compact-sources'] if compact else []),'--snapshots',out/'source.json',
                          '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',replay)
                for name in ['source.json','system.json','log-context.json']:
                    self.assertEqual((out/name).read_bytes(),(replay/name).read_bytes())

    def test_core_pruning_deduplicates_before_peeling_and_checks_discarded_math(self):
        original=self.core_fixture();source=json.loads((original/'source.json').read_text(encoding='utf-8'))
        row=next(r for r in source['rows'] if any(p['prime']>1000 for side in r['powers'] for p in side))
        source['rows']=[row];snapshot=self.root/'singleton.json';snapshot.write_text(json.dumps(source),encoding='utf-8')
        for copies in [1,2]:
            out=self.root/('duplicate-'+str(copies))
            result=self.call('sieve','build-log-system','--compact-sources','--prune-singletons',
                             '--snapshots',*([snapshot]*copies),'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                             '--directory',out,ok=False)
            self.assertIn('no equations remain',result.stderr);self.assertFalse(out.exists())
        row['forms'][1]=str(int(row['forms'][1])+1);snapshot.write_text(json.dumps(source),encoding='utf-8')
        out=self.root/'bad-discarded-math'
        self.call('sieve','build-log-system','--prune-singletons','--snapshots',snapshot,
                  '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out,ok=False)
        self.assertFalse(out.exists())

    def test_core_pruning_noop_preserves_legacy_artifacts_and_rejects_invalid_bounds(self):
        base=self.relation_base();journal=self.root/'smooth-core'
        self.collect(journal,'--factor-base',base,'--radius','32','--b-max','32')
        outputs=[]
        for name,extra in [('ordinary',[]),('noop',['--prune-singletons'])]:
            out=self.root/name
            self.call('sieve','build-log-system',*extra,'--relations',journal,
                      '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out)
            outputs.append(out)
        for name in ['source.json','system.json','log-context.json']:
            self.assertEqual((outputs[0]/name).read_bytes(),(outputs[1]/name).read_bytes())
        for i,extra in enumerate([['--core-bound','100'],['--prune-singletons','--core-bound','10001'],['--prune-singletons','--core-bound','1']]):
            out=self.root/('bad-core-'+str(i))
            self.call('sieve','build-log-system',*extra,'--relations',journal,
                      '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out,ok=False)
            self.assertFalse(out.exists())

    def wide_relation_base(self,curve,bound):
        polynomial,base=self.root/(curve+'-poly.json'),self.root/(curve+'-base.json')
        self.call('sieve','select-fp2','--curve',curve,'--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound',bound,'--out',base)
        return base

    def test_wide_relations_are_nonempty_independent_and_selective_sides_agree(self):
        for curve,bound,radius,b_max in [('ss-192',10000,64,64),('ss-256',1000000,512,8)]:
            base=self.wide_relation_base(curve,bound)
            previous=None
            for mode in [None,'quartic','quadratic']:
                directory=self.root/(curve+'-'+str(mode))
                extra=[] if mode is None else ['--sieve-first',mode]
                status=self.collect(directory,'--factor-base',base,'--radius',radius,'--b-max',b_max,
                                    '--large-primes','2','--large-prime-bound','1000000000000',
                                    '--cofactor-work','100000','--rows','2',*extra)
                self.assertEqual(status['rows'],2)
                self.assertEqual(audit_relations(directory)['rows'],2)
                self.call('sieve','verify-relations',directory)
                rows=[r for f in relation_frames(directory) for r in f['rows']]
                if curve=='ss-256':self.assertTrue(all(abs(int(r['forms'][1])).bit_length()>128 for r in rows))
                if previous is not None:self.assertEqual(rows,previous)
                previous=rows

    def test_wide_journals_recover_torn_tails_and_reject_rechecksummed_math(self):
        for curve,bound,radius,b_max in [('ss-192',10000,64,64),('ss-256',1000000,512,8)]:
            base=self.wide_relation_base(curve,bound);directory=self.root/(curve+'-recover')
            first=self.collect(directory,'--factor-base',base,'--radius',radius,'--b-max',b_max,
                               '--large-primes','2','--large-prime-bound','1000000000000',
                               '--cofactor-work','100000','--rows','1')
            self.assertEqual(first['rows'],1)
            path=directory/'relations.bin';original=path.read_bytes()
            path.write_bytes(original+bytes([0,1,0,0])+b'torn')
            self.call('sieve','verify-relations',directory,ok=False)
            with self.assertRaises(ValueError):audit_relations(directory)
            resumed=self.collect(directory,'--rows','1');self.assertEqual(resumed['rows'],2)
            raw=path.read_bytes();self.assertTrue(raw.startswith(original))
            self.assertEqual(audit_relations(directory)['rows'],2)
            frames=list(relation_frames(directory));rows=[r for f in frames for r in f['rows']]
            frame=dict(frames[-1],**{'from':0,'rows':rows})
            mutations=[]
            changed=json.loads(json.dumps(frame));changed['rows'][0]['forms'][1]=str(int(changed['rows'][0]['forms'][1])%(2**128));mutations.append(changed)
            if changed==frame:changed['rows'][0]['forms'][1]='0'
            changed=json.loads(json.dumps(frame));changed['rows'][0]['powers'][1][0]['exponent']=193;mutations.append(changed)
            changed=json.loads(json.dumps(frame));changed['rows'][0]['quadratic_denominator_exponent']=0;mutations.append(changed)
            for changed in mutations:
                payload=json.dumps(changed,separators=(',',':')).encode();size=len(payload).to_bytes(4,'little')
                path.write_bytes(raw[:40]+size+payload+hashlib.sha256(raw[8:40]+size+payload).digest())
                self.call('sieve','verify-relations',directory,ok=False)
                with self.assertRaises(ValueError):audit_relations(directory)
            path.write_bytes(raw);self.call('sieve','verify-relations',directory)
            before=path.read_bytes();self.collect(directory,'--radius','1',ok=False);self.assertEqual(path.read_bytes(),before)

    def test_wide_quadratic_collection_and_generated_large_q_batches_replay(self):
        for curve,bound,radius,b_max in [('ss-192',10000,64,64),('ss-256',1000000,512,8)]:
            base=self.wide_relation_base(curve,bound);directory=self.root/(curve+'-unit-rows')
            status=self.collect(directory,'--factor-base',base,'--radius',radius,'--b-max',b_max,
                                '--quadratic-only','--large-primes','2','--large-prime-bound','1000000000000',
                                '--cofactor-work','100000','--rows','2')
            self.assertEqual(status['rows'],2);self.assertEqual(audit_relations(directory)['rows'],2)
            self.call('sieve','verify-relations',directory)
            for frame in relation_frames(directory):
                for row in frame['rows']:
                    self.assertEqual(row['powers'][0],[]);self.assertEqual(row['full_maps'][0],[])
            batch=self.root/(curve+'-large-q')
            status=json.loads(self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                                       '--generate-q','--frobenius-q','--side','quadratic','--q-min','1000001',
                                       '--q-max','1000500','--jobs','4','--radius','2','--b-max','2',
                                       '--large-primes','2','--large-prime-bound','1000000000000',
                                       '--cofactor-work','1000','--workers','2','--seconds','30').stdout)
            self.assertTrue(audit_q_selection(batch,1000001,1000500,4,frobenius=True)['valid'])
            self.assertEqual(status['finished_jobs'],status['planned_jobs'])
            for child in (batch/'jobs').iterdir():
                self.call('sieve','verify-relations',child);self.assertTrue(audit_relations(child)['valid'])

    def test_signed_ate_certificates_replay_full_reverse_tate_and_preserve_v1(self):
        fixture=ROOT/'fixtures/mnt4-ate-pairing.json'
        legacy=ROOT/'fixtures/mnt4-pairing.json'
        proof=json.loads(fixture.read_text(encoding='utf-8'))
        self.call('sieve','verify-mnt4-pairing',fixture)
        self.assertEqual(audit_mnt4(proof)['pairing'],'ate')
        output=self.root/'ate.json'
        self.call('sieve','mnt4-pairing','--pairing','ate','--scalar','11','--out',output)
        self.assertEqual(json.loads(output.read_text(encoding='utf-8')),proof)
        default=self.root/'default-ate.json'
        self.call('sieve','mnt4-pairing','--scalar','11','--out',default)
        self.assertEqual(json.loads(default.read_text(encoding='utf-8')),proof)
        original=json.loads(legacy.read_text(encoding='utf-8'))
        self.call('sieve','verify-mnt4-pairing',legacy)
        self.assertEqual(audit_mnt4(original)['pairing'],'tate')
        mutations=[dict(pairing='tate'),dict(schema=original['schema']),
                   dict(generator_image=original['generator_image']),dict(pairing=None),
                   dict(unknown=True),dict(target_image=['1','0','0','0'])]
        missing=dict(proof);missing.pop('pairing')
        for changed in [dict(proof,**m) for m in mutations]+[missing]:
            output.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','verify-mnt4-pairing',output,ok=False)
            with self.assertRaises(ValueError):audit_mnt4(changed)

    def test_mnt4_benchmark_uses_matched_inputs_and_alternating_order(self):
        report=json.loads(self.call('sieve','benchmark-mnt4','--iterations','1','--repeats','2').stdout)
        self.assertTrue(report['verified'])
        self.assertTrue(report['target_membership_and_image_order_checks_included'])
        self.assertEqual([s['pairing'] for s in report['samples']],['tate','ate','ate','tate'])
        self.assertEqual(len(report['target_scalars']),3)
        self.assertTrue(all(s['iterations']==1 and s['elapsed_ns']>0 for s in report['samples']))
        self.call('sieve','benchmark-mnt4','--iterations','0',ok=False)
        self.call('sieve','benchmark-mnt4','--repeats','1',ok=False)

    def test_mnt4_pairing_has_independent_full_replay_and_rejects_wrong_eigenspaces(self):
        fixture = ROOT / 'fixtures/mnt4-pairing.json'
        self.call('sieve', 'verify-mnt4-pairing', fixture)
        original = json.loads(fixture.read_text(encoding='utf-8'))
        self.assertTrue(audit_mnt4(original)['valid'])
        output = self.root / 'mnt4.json'
        key = next(v['public_key_compressed'] for v in json.loads(
            (ROOT/'fixtures/new-curves.json').read_text(encoding='utf-8')) if v['curve']=='mnt4-126')
        self.call('sieve', 'mnt4-pairing', '--pairing', 'tate', '--target', key, '--out', output)
        generated = json.loads(output.read_text(encoding='utf-8'))
        self.assertEqual(generated, original)
        from audit_mnt4_pairing import Field
        from audit_ecdsa import CURVES
        p, a, b, n, gx, gy, _ = CURVES['mnt4-126']
        for name, value in [('characteristic',p),('subgroup',n)]:
            prime = ROOT / ('fixtures/mnt4-'+name+'-prime.json')
            self.call('sieve','verify-cofactor',prime)
            witness = json.loads(prime.read_text(encoding='utf-8'))
            self.assertEqual(int(witness['number']),value)
            self.assertTrue(audit_cofactor(witness)['complete'])
        field = Field(p, int(original['nonresidue'],16))
        self.assertEqual(tuple(int(v,16) for v in original['target_image']),
                         field.power(tuple(int(v,16) for v in original['generator_image']),17))
        mutations = [dict(nonresidue='1'), dict(embedding_degree=2), dict(extension_curve_order='1'),
                     dict(g2=[[format(gx,'x'),'0','0','0'],[format(gy,'x'),'0','0','0']]),
                     dict(generator_image=['1','0','0','0']),dict(target=['0','0']),
                     dict(target_image=['00','0','0','0']),dict(unknown=True),
                     dict(g2=[['1','0','0','0'],original['g2'][1]]),
                     dict(characteristic='1'),dict(subgroup_order='1'),dict(g2=[original['g2'][0]])]
        for mutation in mutations:
            changed = dict(original, **mutation)
            output.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','verify-mnt4-pairing',output,ok=False)
            with self.assertRaises(ValueError): audit_mnt4(changed)
        output.write_bytes(b'keep')
        self.call('sieve','mnt4-pairing','--scalar','11','--out',output,ok=False)
        self.assertEqual(output.read_bytes(),b'keep')
        output.write_bytes(b' '*65537)
        self.call('sieve','verify-mnt4-pairing',output,ok=False)
        missing = self.root/'no-mnt4.json'
        for scalar in ['0','00',format(n,'x')]:
            self.call('sieve','mnt4-pairing','--scalar',scalar,'--out',missing,ok=False)
            self.assertFalse(missing.exists())

    def test_log_extension_commands_reject_unverified_bases_and_preserve_outputs(self):
        missing=self.root/'missing-base'
        output=self.root/'extension.json'
        self.call('sieve','extend-field-logs','--logs',missing,'--relations',self.root/'missing-relations','--out',output,ok=False)
        self.assertFalse(output.exists())
        self.call('sieve','verify-log-extension','--logs',missing,'--certificate',output,ok=False)
        self.call('sieve','extend-field-logs','--logs',missing,'--snapshots',self.root/'missing-source.json','--out',output,ok=False)
        self.assertFalse(output.exists())
        output.write_bytes(b'keep')
        self.call('sieve','extend-field-logs','--logs',missing,'--relations',self.root/'missing-relations','--out',output,ok=False)
        self.assertEqual(output.read_bytes(),b'keep')
        self.call('sieve','field-lift','--logs',missing,'--coefficients=1,1','--out',output,ok=False)
        self.assertEqual(output.read_bytes(),b'keep')
        for pair in ['0,0','1000001,1','1','abc,1']:
            invalid=self.root/'invalid-lift.json'
            self.call('sieve','field-lift','--logs',missing,'--coefficients='+pair,'--out',invalid,ok=False)
            self.assertFalse(invalid.exists())

    def test_large_special_q_exact_powers_resume_and_independent_audits(self):
        for curve in ['ss-36','ss-52','ss-128']:
            polynomial=self.root/(curve+'-poly.json')
            self.call('sieve','select-fp2','--curve',curve,'--out',polynomial)
            base,expanded=self.root/(curve+'-small.json'),self.root/(curve+'-expanded.json')
            for output,bound in [(base,'1000'),(expanded,'2000')]:
                self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound',bound,'--out',output)
            larger=json.loads(expanded.read_text(encoding='utf-8'))
            for side,name in enumerate(['quartic','quadratic']):
                entry=next(e for e in larger['sides'][side]['ordinary'] if e['prime']>1000)
                q,r=entry['prime'],entry['roots'][0]
                options=['--factor-base',base,'--radius','12','--b-max','12','--large-primes','2',
                         '--cofactor-work','10000','--special-q',str(q),'--special-q-root',str(r),'--special-q-side',name]
                directory=self.root/(curve+'-'+name)
                first=self.collect(directory,*options,'--rows','1')
                if curve=='ss-36': self.assertEqual(first['rows'],1)
                with (directory/'relations.bin').open('ab') as f:f.write(b'\x01')
                self.call('sieve','verify-relations',directory,ok=False)
                result=self.collect(directory,'--sieve-first',name)
                self.assertTrue(result['grid_finished'])
                self.assertEqual(audit_relations(directory)['rows'],result['rows'])
                self.call('sieve','verify-relations',directory)
                rows=[r for frame in relation_frames(directory) for r in frame['rows']]
                for row in rows:
                    forced=next(p for p in row['powers'][side] if p['prime']==q)
                    self.assertEqual(forced['root'],r)
                    self.assertGreaterEqual(forced['exponent'],1)
                    for powers in row['powers']:
                        self.assertLessEqual(sum(p['exponent'] for p in powers if p['prime']>1000),2)
                if curve=='ss-36':
                    comparison=self.root/(curve+'-'+name+'-comparison')
                    self.collect(comparison,*options)
                    other=[r for frame in relation_frames(comparison) for r in frame['rows']]
                    self.assertEqual(rows,other)
                    logs=self.root/(curve+'-'+name+'-logs')
                    self.call('sieve','build-log-system','--relations',directory,'--unit-maps',
                              ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',logs)
                    self.assertTrue(audit_log_system(logs)['valid'])

    def test_large_special_q_rejects_invalid_ideals_and_wide_prime_metadata_is_audited(self):
        base=self.relation_base()
        for name,q,r,extra in [('composite','10001','1',[]),('root','10009','0',[]),
                               ('smooth','10009','1',['--large-primes','0']),
                               ('outside','100003','1',['--large-prime-bound','10001'])]:
            options=['--factor-base',base,'--radius','1','--b-max','1','--special-q-side','quartic',
                     '--special-q',q,'--special-q-root',r,'--large-primes','2']
            if extra:
                if extra[0] in options:options[options.index(extra[0])+1]=extra[1]
                else:options+=extra
            invalid=self.root/name
            self.collect(invalid,*options,ok=False)
            self.assertFalse((invalid/'manifest.json').exists())
        polynomial,wide_base=self.root/'wide-poly.json',self.root/'wide-base.json'
        self.call('sieve','select-fp2','--curve','ss-128','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','1000','--out',wide_base)
        directory=self.root/'wide'
        result=self.collect(directory,'--factor-base',wide_base,'--radius','1','--b-max','1',
                            '--large-primes','2','--large-prime-bound','1000000000000','--cofactor-work','1000','--special-q-side','quadratic',
                            '--special-q','34359738467','--special-q-root','32025845577')
        self.assertTrue(result['grid_finished'])
        self.assertEqual(result['special_q']['prime'],34359738467)
        self.assertEqual(result['special_q']['root'],32025845577)
        self.assertEqual(audit_relations(directory)['next_index'],3)

    def test_special_q_lattices_all_curves_resume_and_independent_audit(self):
        for curve in ['ss-36', 'ss-52', 'ss-128']:
            polynomial, base = self.root/(curve+'-poly.json'), self.root/(curve+'-base.json')
            self.call('sieve','select-fp2','--curve',curve,'--out',polynomial)
            self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound',
                      '10000' if curve=='ss-36' else '1000','--out',base)
            fb=json.loads(base.read_text(encoding='utf-8'))
            for side, name in enumerate(['quartic','quadratic']):
                entry=fb['sides'][side]['ordinary'][0]
                q,r=entry['prime'],entry['roots'][0]
                directory=self.root/(curve+'-'+name)
                self.collect(directory,'--factor-base',base,'--radius','24','--b-max','24',
                             '--special-q',str(q),'--special-q-root',str(r),'--special-q-side',name,'--rows','1')
                self.collect(directory,'--special-q',str(q),'--special-q-root',str(r),'--special-q-side',name,ok=False)
                manifest=(directory/'manifest.json').read_bytes()
                journal=(directory/'relations.bin').read_bytes()
                corrupted=json.loads(manifest)
                corrupted['special_q']['basis'][0][0]+=1
                (directory/'manifest.json').write_text(json.dumps(corrupted),encoding='utf-8')
                self.call('sieve','verify-relations',directory,ok=False)
                self.collect(directory,ok=False)
                self.assertEqual((directory/'relations.bin').read_bytes(),journal)
                (directory/'manifest.json').write_bytes(manifest)
                with (directory/'relations.bin').open('ab') as f: f.write(b'\x01')
                self.call('sieve','verify-relations',directory,ok=False)
                result=self.collect(directory,'--sieve-first',name)
                self.assertTrue(result['grid_finished'])
                self.assertEqual(audit_relations(directory)['rows'],result['rows'])
                self.call('sieve','verify-relations',directory)
                rows=[row for frame in relation_frames(directory) for row in frame['rows']]
                self.assertTrue(all(any(p['prime']==q and p['root']==r for p in row['powers'][side]) for row in rows))
                if curve=='ss-36':
                    self.assertGreater(len(rows),0,(curve,name))
                    output=self.root/('log-'+name)
                    self.call('sieve','build-log-system','--relations',directory,'--unit-maps',
                              ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',output)
                    self.assertTrue(audit_log_system(output)['valid'])

    def test_special_q_collection_has_complete_primitive_smooth_grid_and_rejects_bad_jobs(self):
        base=self.relation_base()
        fb=json.loads(base.read_text(encoding='utf-8'))
        entry=fb['sides'][0]['ordinary'][0]
        q,r=entry['prime'],entry['roots'][0]
        directory=self.root/'lattice'
        result=self.collect(directory,'--factor-base',base,'--radius','24','--b-max','24',
                            '--special-q',str(q),'--special-q-root',str(r),'--special-q-side','quartic')
        self.assertTrue(result['grid_finished'])
        job=json.loads((directory/'manifest.json').read_text(encoding='utf-8'))
        x,y=job['special_q']['basis']
        g=list(map(int,fb['polynomial']['g']))
        v,u=g[2],g[1]
        d=u*u-4*g[0]*v
        primes=[{e['prime'] for e in side['ordinary']} for side in fb['sides']]
        expected=set()
        for j in range(1,25):
            for i in range(-24,25):
                a,b=x[0]*i+y[0]*j,x[1]*i+y[1]*j
                if b<0: a,b=-a,-b
                if b==0 or math.gcd(a,b)!=1 or math.gcd(b,v)!=1: continue
                f=a**4+b**4
                h=v*a*a-u*a*b+g[0]*b*b
                if h==0 or math.gcd(h,v*d)!=1: continue
                norms=[f//(2 if a%2 and b%2 else 1),abs(h)]
                for side in range(2):
                    for p in primes[side]:
                        while norms[side]%p==0: norms[side]//=p
                if norms==[1,1]: expected.add((a,b))
        rows=[row for frame in relation_frames(directory) for row in frame['rows']]
        self.assertEqual({(row['a'],row['b']) for row in rows},expected)
        self.assertEqual(len(rows),len(expected))
        large=self.root/'lattice-large'
        self.collect(large,'--factor-base',base,'--radius','16','--b-max','16','--large-primes','2',
                     '--cofactor-work','10000','--special-q',str(q),'--special-q-root',str(r),
                     '--special-q-side','quartic','--sieve-first','quadratic')
        report=audit_relations(large)
        self.assertEqual(report['next_index'],33*16)
        self.assertGreater(report['rows'],0)
        for label,extra in [('bound',['--radius','1000000','--b-max','1000000']),
                            ('root',['--special-q-root',str(q)]),('nonideal',['--special-q-root','0'])]:
            options=['--radius','24','--b-max','24','--special-q',str(q),'--special-q-root',str(r),'--special-q-side','quartic']
            for key,value in zip(extra[::2],extra[1::2]): options[options.index(key)+1]=value
            invalid=self.root/label
            self.collect(invalid,'--factor-base',base,*options,ok=False)
            self.assertFalse((invalid/'manifest.json').exists())

    def test_selective_side_collection_preserves_rows_and_cross_strategy_resume(self):
        base=self.relation_base()
        normal=self.root/'normal'
        full=self.collect(normal,'--factor-base',base,'--radius','32','--b-max','32')
        saved=lambda p:[r for f in relation_frames(p) for r in f['rows']]
        for side,other in [('quartic','quadratic'),('quadratic','quartic')]:
            first=self.root/side
            self.collect(first,'--factor-base',base,'--radius','32','--b-max','32','--sieve-first',side,'--rows','1')
            resumed=self.collect(first,'--sieve-first',other)
            self.assertEqual(full['rows'],resumed['rows'])
            self.assertEqual((normal/'manifest.json').read_bytes(),(first/'manifest.json').read_bytes())
            self.assertEqual(saved(normal),saved(first))
            self.assertEqual(audit_relations(first)['rows'],full['rows'])
        self.collect(self.root/'invalid','--factor-base',base,'--quadratic-only','--sieve-first','quartic',ok=False)
        self.assertFalse((self.root/'invalid').exists())
        quadratic=self.root/'quadratic-unit'
        self.collect(quadratic,'--factor-base',base,'--quadratic-only','--radius','16','--b-max','16')
        journal=(quadratic/'relations.bin').read_bytes()
        self.collect(quadratic,'--sieve-first','quadratic',ok=False)
        self.assertEqual((quadratic/'relations.bin').read_bytes(),journal)

    def test_real_ss128_quadratic_unit_word_has_independent_full_rank_and_image_audit(self):
        path=ROOT/'fixtures/sieve-unit-class-ss128.json'
        proof=json.loads(path.read_text(encoding='utf-8'))
        self.call('sieve','verify-unit-class',path)
        report=audit_unit_class(proof)
        self.assertEqual(report['curve'],'ss-128')
        self.assertEqual(report['terms'],7002)
        self.assertTrue(report['quadratic_unit_rank_certified'])
        self.assertFalse(report['complete_nfs'])

    def test_quadratic_only_collection_resume_audit_and_two_sided_rejection(self):
        base=self.relation_base()
        directory=self.root/'quadratic'
        first=self.collect(directory,'--factor-base',base,'--quadratic-only','--radius','32','--b-max','32','--rows','1')
        self.assertTrue(first['quadratic_only'])
        self.assertEqual(first['rows'],1)
        self.collect(directory,'--quadratic-only',ok=False)
        journal=directory/'relations.bin'
        original=journal.read_bytes()
        with journal.open('ab') as stream:
            stream.write(b'\x01')
        self.call('sieve','verify-relations',directory,ok=False)
        self.assertEqual(journal.read_bytes(),original+b'\x01')
        result=self.collect(directory)
        self.assertTrue(result['quadratic_only'])
        self.assertEqual(audit_relations(directory)['rows'],result['rows'])
        rows=[r for frame in relation_frames(directory) for r in frame['rows']]
        self.assertTrue(rows)
        self.assertTrue(all(r['powers'][0]==r['full_maps'][0]==[] for r in rows))
        out=self.root/'invalid-log-system'
        self.call('sieve','build-log-system','--relations',directory,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',out,ok=False)
        self.assertFalse(out.exists())
        proof=json.loads((ROOT/'fixtures/sieve-unit-class-ss36.json').read_text(encoding='utf-8'))
        proof['source']['manifest']['method']='primitive-ordinary-smooth-quadratic-unit/v1'
        for row in proof['source']['rows']:
            row['powers'][0]=[]
            row['full_maps'][0]=[]
        self.certificate.write_text(json.dumps(proof),encoding='utf-8')
        self.call('sieve','verify-unit-class',self.certificate)
        self.assertTrue(audit_unit_class(proof)['quadratic_unit_rank_certified'])
        both=self.root/'both'
        self.collect(both,'--factor-base',base,'--radius','32','--b-max','32')
        equations=self.root/'valid-log-system'
        self.call('sieve','build-log-system','--relations',both,'--unit-maps',self.certificate,'--directory',equations)
        self.assertTrue(audit_log_system(equations)['valid'])
        large=self.root/'quadratic-large'
        self.collect(large,'--factor-base',base,'--quadratic-only','--radius','16','--b-max','16','--large-primes','2','--large-prime-bound','1000000')
        self.assertGreater(audit_relations(large)['rows'],0)

    def test_quadratic_only_special_q_batch_matches_standalone_and_rejects_wrong_side(self):
        polynomial, base, roots = (self.root/name for name in ('poly.json','base.json','roots.json'))
        self.call('sieve','select-fp2','--curve','ss-36','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','1000','--out',base)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','2000','--out',roots)
        larger=json.loads(roots.read_text(encoding='utf-8'))
        entry=next(e for e in larger['sides'][1]['ordinary'] if e['prime']>1000)
        q,r=entry['prime'],entry['roots'][0]
        common=['--factor-base',base,'--quadratic-only','--radius','12','--b-max','12',
                '--large-primes','2','--large-prime-bound','1000000','--cofactor-work','10000']
        single=self.root/'single-q'
        first=self.collect(single,*common,'--special-q-side','quadratic','--special-q',str(q),
                           '--special-q-root',str(r),'--rows','1')
        self.assertTrue(first['quadratic_only'])
        self.collect(single,'--quadratic-only',ok=False)
        done=self.collect(single)
        self.assertTrue(done['grid_finished'])
        self.assertGreater(done['rows'],0)
        self.assertEqual(audit_relations(single)['rows'],done['rows'])
        self.call('sieve','verify-relations',single)
        rows=lambda directory:[row for frame in relation_frames(directory) for row in frame['rows']]
        self.assertTrue(all(row['powers'][0]==row['full_maps'][0]==[] and
                            any(p['prime']==q and p['root']==r for p in row['powers'][1])
                            for row in rows(single)))
        manifest=single/'manifest.json';original=manifest.read_bytes()
        changed=json.loads(original);changed['special_q']['side']=0
        manifest.write_text(json.dumps(changed),encoding='utf-8')
        self.call('sieve','verify-relations',single,ok=False)
        with self.assertRaises(ValueError):audit_relations(single)
        manifest.write_bytes(original)
        self.collect(self.root/'wrong-side',*common,'--special-q-side','quartic',
                     '--special-q',str(q),'--special-q-root',str(r),ok=False)
        invalid=self.root/'invalid-log-system'
        self.call('sieve','build-log-system','--relations',single,'--unit-maps',
                  ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',invalid,ok=False)

        small=json.loads(base.read_text(encoding='utf-8'))
        small_ideal=small['sides'][1]['ordinary'][0]
        smooth=self.root/'smooth-q'
        self.collect(smooth,'--factor-base',base,'--quadratic-only','--radius','24','--b-max','24',
                     '--large-primes','0','--special-q-side','quadratic',
                     '--special-q',str(small_ideal['prime']),'--special-q-root',str(small_ideal['roots'][0]))
        basis=json.loads((smooth/'manifest.json').read_text())['special_q']['basis']
        g=list(map(int,small['polynomial']['g']));v,u=g[2],g[1]
        discriminant=u*u-4*g[0]*v
        ordinary=[entry['prime'] for entry in small['sides'][1]['ordinary']]
        expected=set()
        for j in range(1,25):
            for i in range(-24,25):
                a,b=basis[0][0]*i+basis[1][0]*j,basis[0][1]*i+basis[1][1]*j
                if b<0:a,b=-a,-b
                if b==0 or math.gcd(a,b)!=1 or math.gcd(b,v)!=1:continue
                norm=abs(v*a*a-u*a*b+g[0]*b*b)
                if norm==0 or math.gcd(norm,v*discriminant)!=1:continue
                for prime in ordinary:
                    while norm%prime==0:norm//=prime
                if norm==1:expected.add((a,b))
        self.assertEqual({(row['a'],row['b']) for row in rows(smooth)},expected)
        self.assertEqual(audit_relations(smooth)['rows'],len(expected))

        batch=self.root/'unit-q-batch'
        status=json.loads(self.call('sieve','collect-batch','--directory',batch,*common,
            '--q-factor-base',roots,'--side','quadratic','--q-min','1001','--q-max','2000',
            '--jobs','2','--workers','2','--share-base').stdout)
        self.assertEqual(status['planned_jobs'],2)
        checked=json.loads(self.call('sieve','batch-status',batch).stdout)
        self.assertTrue(checked['journals_verified'])
        self.assertEqual(audit_q_selection(batch,1001,2000,2)['selected_ideals'],2)
        self.call('sieve','collect-batch','--directory',batch,'--quadratic-only',ok=False)
        self.call('sieve','collect-batch','--directory',self.root/'wrong-side-batch',*common,
                  '--q-factor-base',roots,'--side','quartic','--q-min','1001',
                  '--q-max','2000','--jobs','1',ok=False)
        self.call('sieve','collect-batch','--directory',self.root/'unsupported-orbits',*common,
                  '--q-factor-base',roots,'--side','quadratic','--frobenius-q',ok=False)
        for index,job in enumerate(checked['jobs']):
            child=batch/'jobs'/f'{index:06}'
            self.assertTrue(job['quadratic_only'])
            self.assertEqual(audit_relations(child)['rows'],job['rows'])
            ideal=job['special_q']; standalone=self.root/f'standalone-{index}'
            self.collect(standalone,*common,'--special-q-side','quadratic',
                '--special-q',str(ideal['prime']),'--special-q-root',str(ideal['root']))
            self.assertEqual(rows(child),rows(standalone))
        self.call('sieve','collect-batch','--directory',batch,'--workers','2')
        self.assertTrue(json.loads(self.call('sieve','batch-status',batch).stdout)['journals_verified'])
        grid=self.root/'unit-grid-batch'
        self.call('sieve','collect-batch','--directory',grid,*common,'--grid','--jobs','2',
                  '--workers','2','--share-base')
        self.assertTrue(audit_grid_batch(grid)['valid'])
        direct=self.root/'unit-grid-direct'
        self.collect(direct,*common)
        without_index=lambda item:{k:v for k,v in item.items() if k!='index'}
        partitioned=[without_index(row) for index in range(2)
                     for row in rows(grid/'jobs'/f'{index:06}')]
        self.assertEqual(sorted(partitioned,key=lambda r:(r['b'],r['a'])),
                         sorted(map(without_index,rows(direct)),key=lambda r:(r['b'],r['a'])))

    def test_relation_unit_witness_integrates_without_changing_legacy_equation_semantics(self):
        from audit_log_system import prepare_witness
        base=self.relation_base()
        relations=self.root/'relations'
        self.collect(relations,'--factor-base',base,'--radius','32','--b-max','32')
        witnesses=[ROOT/'fixtures/sieve-unit-maps-ss-36.json',ROOT/'fixtures/sieve-unit-class-ss36.json']
        contexts=[]
        for i,witness in enumerate(witnesses):
            directory=self.root/('equations-'+str(i))
            self.call('sieve','build-log-system','--relations',relations,'--unit-maps',witness,'--directory',directory)
            self.call('sieve','verify-log-system',directory)
            self.assertTrue(audit_log_system(directory)['valid'])
            contexts.append(json.loads((directory/'log-context.json').read_text(encoding='utf-8')))
        self.assertEqual(contexts[0]['columns'],contexts[1]['columns'])
        self.assertEqual(contexts[0]['source_sha256'],contexts[1]['source_sha256'])
        for witness in witnesses:
            prepare_witness(json.loads(witness.read_text(encoding='utf-8')))
        bad=json.loads(witnesses[1].read_text(encoding='utf-8'))
        bad['quadratic_field_image']=['0','0']
        self.certificate.write_text(json.dumps(bad),encoding='utf-8')
        output=self.root/'invalid-equations'
        self.call('sieve','build-log-system','--relations',relations,'--unit-maps',self.certificate,'--directory',output,ok=False)
        self.assertFalse(output.exists())
        with self.assertRaises(ValueError):prepare_witness(bad)

    def test_relation_unit_class_checks_complete_divisors_maps_and_actual_field_images(self):
        path=ROOT/'fixtures/sieve-unit-class-ss36.json'
        proof=json.loads(path.read_text(encoding='utf-8'))
        self.call('sieve','verify-unit-class',path)
        self.assertTrue(audit_unit_class(proof)['quadratic_unit_rank_certified'])
        for variant in range(7):
            changed=json.loads(json.dumps(proof))
            if variant==0: changed['coefficients'][0]='0'
            elif variant==1: changed['source']['rows'][0]['quadratic_denominator_exponent']=0
            elif variant==2: changed['quadratic_full_vector'][1]='0'
            elif variant==3: changed['quadratic_field_image']=['0','0']
            elif variant==4: changed['source']['rows'][0]['powers'][1][0]['root']+=1
            elif variant==5: changed['complete_nfs']=True
            else: changed['unknown']=True
            self.certificate.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','verify-unit-class',self.certificate,ok=False)
            with self.assertRaises(ValueError):audit_unit_class(changed)
        self.certificate.write_text('saved',encoding='utf-8')
        self.call('sieve','unit-class','--relations',self.root/'missing','--out',self.certificate,ok=False)
        self.assertEqual(self.certificate.read_text(encoding='utf-8'),'saved')

    def test_curve_results_bind_both_actual_pairings_and_the_original_curve_scalar(self):
        from audit_curve_target import CURVES, GENERATORS, multiply, pairing
        vectors=json.loads((ROOT/'fixtures/sieve-pairings.json').read_text(encoding='utf-8'))
        for case in vectors['cases']:
            curve=case['curve']
            p,_=CURVES[curve]
            q=multiply(int(vectors['scalar'],16),GENERATORS[curve],p)
            self.assertEqual([format(v,'x') for v in q],case['target'])
            self.assertEqual([format(v,'x') for v in pairing(GENERATORS[curve],curve)],case['base_pairing'])
            self.assertEqual([format(v,'x') for v in pairing(q,curve)],case['target_pairing'])
        recovered=ROOT/'fixtures/sieve-curve-target-ss36.json'
        proof=json.loads(recovered.read_text(encoding='utf-8'))
        self.call('sieve','verify-curve-target',recovered)
        self.assertEqual(audit_curve_target(proof)['scalar'],'75bcd15')
        p,ell=CURVES['ss-36']
        mutations=[dict(scalar='75bcd16'),dict(scalar='00'),dict(scalar='0'),
                   dict(generator_log='0'),dict(target_log=format((int(proof['target_log'],16)+1)%ell,'x')),
                   dict(target=['0','0']),dict(target=[format(p,'x'),'1']),
                   dict(target=[format(v,'x') for v in GENERATORS['ss-36']]),dict(unknown=True),
                   dict(generator_log=format(int(proof['generator_log'],16)*2%ell,'x'),
                        target_log=format(int(proof['target_log'],16)*2%ell,'x'))]
        for mutation in mutations:
            changed=dict(proof,**mutation)
            self.certificate.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','verify-curve-target',self.certificate,ok=False)
            with self.assertRaises(ValueError): audit_curve_target(changed)
        self.certificate.write_bytes(b' '*65537)
        self.call('sieve','verify-curve-target',self.certificate,ok=False)
        self.certificate.write_text(json.dumps(proof),encoding='utf-8')
        original=self.certificate.read_bytes()
        rejected=self.call('sieve','curve-target','--logs',self.root/'missing',
                           '--target=0,0','--out',self.certificate,ok=False)
        self.assertIn('refusing overwrite',rejected.stderr)
        self.assertEqual(self.certificate.read_bytes(),original)
        out=self.root/'no-curve-answer.json'
        for coordinate,reason in [('0','expected two target coordinates'),('00,1','canonical')]:
            rejected=self.call('sieve','curve-target','--logs',self.root/'missing',
                               '--target='+coordinate,'--out',out,ok=False)
            self.assertIn(reason,rejected.stderr)
            self.assertFalse(out.exists())
        for extra in [[],['--curve','ss-36','--backend','native'],
                      ['--curve','ss-36','--max-seconds','86401']]:
            rejected=self.call('solve','--handle','sieve_test','--field-logs',self.root/'missing',
                               '--out',out,*extra,ok=False)
            self.assertIn('--field-logs requires',rejected.stderr)
            self.assertFalse(out.exists())
        self.call('solve','--handle','sieve_test','--sieve-trials','1','--out',out,ok=False)
        self.call('solve','--handle','sieve_test','--field-logs',self.root/'missing',
                  '--checkpoint',self.root/'checkpoint','--out',out,ok=False)

    def test_individual_field_result_proofs_are_checked_without_trusting_search_or_precomputation(self):
        from audit_log_system import generator
        recovered=ROOT/'fixtures/sieve-field-target-ss36.json'
        self.call("sieve","verify-field-target",recovered)
        self.assertEqual(audit_field_target(json.loads(recovered.read_text(encoding="utf-8")))['logarithm'],'75bcd15')
        for curve in ("ss-36","ss-52","ss-128","ss-192","ss-256"):
            polynomial=self.root/(curve+".json")
            self.call("sieve","select-fp2","--curve",curve,"--out",polynomial)
            poly=json.loads(polynomial.read_text(encoding="utf-8"))
            p,ell=int(poly['characteristic'],16),int(poly['subgroup_order'],16)
            G=[int(v,16) for v in generator(poly,ell)]
            def multiply(a,b):
                return [(a[0]*b[0]-a[1]*b[1])%p,(a[0]*b[1]+a[1]*b[0])%p]
            value=123456789
            z=[1,0]
            base=G[:]
            exponent=value
            while exponent:
                if exponent&1: z=multiply(z,base)
                base=multiply(base,base)
                exponent>>=1
            z=multiply(z,[7,0])
            proof=dict(schema="ecdlp-participant/sieve-field-logarithm/v1",polynomial=poly,
                       element=[format(v,'x') for v in z],logarithm=format(value,'x'))
            self.certificate.write_text(json.dumps(proof),encoding="utf-8")
            self.call("sieve","verify-field-target",self.certificate)
            self.assertTrue(audit_field_target(proof)['valid'])
            for key,bad in [('logarithm',format(value+1,'x')),('element',['0','0']),
                            ('element',[format(p,'x'),'1']),('logarithm','00'),('unknown',True)]:
                changed=dict(proof,**{key:bad})
                self.certificate.write_text(json.dumps(changed),encoding="utf-8")
                self.call("sieve","verify-field-target",self.certificate,ok=False)
                with self.assertRaises(ValueError): audit_field_target(changed)
        self.certificate.write_bytes(b' '*65537)
        self.call("sieve","verify-field-target",self.certificate,ok=False)
        self.certificate=self.root/'no-answer.json'
        rejected=self.call("sieve","field-target","--logs",self.root/'missing',"--element=0,0",
                           "--out",self.certificate,ok=False)
        self.assertIn("requires a nonzero element",rejected.stderr)
        self.assertFalse(self.certificate.exists())

    def test_field_logs_refuse_mismatched_or_incomplete_mathematical_evidence(self):
        base=self.relation_base()
        relations=self.root/"relations"
        self.collect(relations,"--factor-base",base,"--radius","32","--b-max","32")
        bundle=self.root/"equations"
        self.call("sieve","build-log-system","--relations",relations,"--unit-maps",
                  ROOT/"fixtures/sieve-unit-maps-ss-36.json","--directory",bundle)
        self.system=bundle/"system.json"
        self.linear("solve","--filter")
        output=self.root/"field-logs"
        wrong_rank=ROOT/"fixtures/sieve-rank-ss128.json"
        for threads in ('1', '3'):
            self.call("sieve","certify-field-logs","--directory",bundle,"--solution",self.certificate,
                      "--rank",wrong_rank,"--out",output,"--threads",threads,ok=False)
            self.assertFalse(output.exists())
        original=json.loads(self.certificate.read_text(encoding="utf-8"))
        original['mode']='kernel'
        self.certificate.write_text(json.dumps(original),encoding="utf-8")
        self.call("sieve","certify-field-logs","--directory",bundle,"--solution",self.certificate,
                  "--rank",wrong_rank,"--out",output,ok=False)
        self.assertFalse(output.exists())
        output.mkdir()
        marker=output/"keep.txt"
        marker.write_text("existing",encoding="utf-8")
        self.call("sieve","certify-field-logs","--directory",bundle,"--solution",self.certificate,
                  "--rank",wrong_rank,"--out",output,ok=False)
        self.assertEqual(marker.read_text(encoding="utf-8"),"existing")
        self.call("sieve","verify-field-logs",output,ok=False)

    def rank(self, *extra, ok=True):
        return self.call("sieve", "rank", "--system", self.system,
                         "--out", self.certificate, *extra, ok=ok)

    def test_rank_proofs_cover_every_subgroup_and_independent_cross_gram_checks(self):
        fixture_system = ROOT / "fixtures/sieve-linear-ss128.json"
        fixture_proof = ROOT / "fixtures/sieve-rank-ss128.json"
        self.call("sieve", "verify-rank", "--system", fixture_system, "--certificate", fixture_proof)
        self.assertTrue(audit_rank(json.loads(fixture_system.read_text(encoding="utf-8")),
                                   json.loads(fixture_proof.read_text(encoding="utf-8")))["full_column_rank"])
        catalog = json.loads(self.call('curves').stdout)
        self.assertEqual(len(catalog), 47)
        self.assertEqual(len(RANK_ORDERS), 45)
        self.assertEqual(set(RANK_ORDERS), {row['curve'] for row in catalog} - {'rfc6509', 'bn-160'})
        for curve, ell in RANK_ORDERS.items():
            values = [[ell-1, 2, 3], [0, ell-2, 4], [0, 0, ell-3], [2, 1, 3]]
            system = dict(schema="ecdlp-participant/sieve-linear-system/v2", curve=curve, columns=3,
                          rows=[[[i,format(v,"x")] for i,v in enumerate(row)] for row in values], rhs=None)
            self.system.write_text(json.dumps(system), encoding="utf-8")
            self.certificate = self.root / f"rank-{curve}.json"
            self.rank()
            proof = json.loads(self.certificate.read_text(encoding="utf-8"))
            self.assertEqual(proof["witness"]["kind"], "conjugate")
            self.assertTrue(audit_rank(system, proof)["full_column_rank"])
            self.call("sieve", "verify-rank", "--system", self.system, "--certificate", self.certificate)

    def test_rank_filter_replay_binds_pivots_coefficients_and_all_witness_metadata(self):
        rows = [[(0,1),(1,2)], [(4,2),(1,1),(2,1)], [(4,3),(2,1),(3,2)],
                [(1,1),(2,2),(3,3)], [(1,2),(2,1),(3,1)], [(1,3),(2,1),(3,2)], [(1,1),(2,3),(3,2)]]
        self.save(5, rows)
        system = json.loads(self.system.read_text(encoding="utf-8"))
        self.rank("--filter")
        original = self.certificate.read_bytes()
        proof = json.loads(original)
        self.assertEqual(proof["method"], "filtered-normal-cg-replay/v2")
        self.assertEqual(proof["pivots"], 2)
        self.assertEqual(proof["core_columns"], 3)
        self.assertTrue(audit_rank(system, proof)["full_column_rank"])
        self.call("sieve", "verify-rank", "--system", self.system, "--certificate", self.certificate)
        self.rank("--filter", ok=False)
        self.assertEqual(self.certificate.read_bytes(), original)
        for field, value in [("schema","future"),("method","future"),("system_sha256","0"*64),
                             ("pivots",3),("core_columns",2),("core_sha256","0"*64),
                             ("filter",False),("witness/gram/0","0"),("witness/diagonal/0","0"),
                             ("witness/start/0","00"),("witness/gram",[]),("unknown",True)]:
            changed = json.loads(original)
            parts=field.split("/")
            target=changed
            for key in parts[:-1]:
                target=target[int(key)] if isinstance(target,list) else target[key]
            target[int(parts[-1]) if isinstance(target,list) else parts[-1]]=value
            self.certificate.write_text(json.dumps(changed),encoding="utf-8")
            self.call("sieve", "verify-rank", "--system", self.system, "--certificate", self.certificate, ok=False)
            with self.assertRaises(ValueError):
                audit_rank(system,changed)
        self.certificate.write_bytes(original)
        self.system.write_text(json.dumps(dict(system,rows=[[[0,1]]])),encoding="utf-8")
        self.call("sieve", "verify-rank", "--system", self.system, "--certificate", self.certificate, ok=False)

    def test_legacy_degree_two_rank_certificate_still_verifies(self):
        system_path = ROOT / "fixtures/sieve-rank-degree-two-legacy-system.json"
        certificate_path = ROOT / "fixtures/sieve-rank-degree-two-legacy-certificate.json"
        system = json.loads(system_path.read_text(encoding="utf-8"))
        certificate = json.loads(certificate_path.read_text(encoding="utf-8"))
        self.assertEqual(certificate["method"], "filtered-normal-cg-replay/v1")
        self.assertTrue(certificate["filter"])
        self.assertEqual(certificate["pivots"], 0)
        self.assertTrue(audit_rank(system, certificate)["full_column_rank"])
        self.call("sieve", "verify-rank", "--system", system_path,
                  "--certificate", certificate_path)
        self.system.write_bytes(system_path.read_bytes())
        self.rank("--filter")
        current = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertEqual(current["method"], "filtered-normal-cg-replay/v2")
        self.assertEqual(current["pivots"], 4)
        self.assertEqual(current["witness"], {"kind": "elimination"})
        self.assertTrue(audit_rank(system, current)["full_column_rank"])
        self.call("sieve", "verify-rank", "--system", self.system,
                  "--certificate", self.certificate)

    def test_rank_failure_or_early_convergence_never_writes_a_false_certificate(self):
        for rows in ([[[0,1],[1,2]],[[0,2],[1,4]]], [[[0,1]]]):
            self.save(2, rows)
            for extra in ([], ["--filter"]):
                self.rank(*extra, ok=False)
                self.assertFalse(self.certificate.exists())
        self.save(2, [[(0,1)],[(1,1)]], ["1","2"])
        system = json.loads(self.system.read_text(encoding="utf-8"))
        self.rank("--filter")
        proof=json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertEqual(proof["witness"], {"kind":"elimination"})
        self.assertTrue(audit_rank(system,proof)["full_column_rank"])
        self.call("sieve","verify-rank","--system",self.system,"--certificate",self.certificate)
        unknown = dict(proof, witness={"kind":"elimination", "unexpected":True})
        self.certificate.write_text(json.dumps(unknown),encoding="utf-8")
        self.call("sieve","verify-rank","--system",self.system,"--certificate",self.certificate,ok=False)
        with self.assertRaises(ValueError):
            audit_rank(system,unknown)
        self.certificate = self.root / "inconsistent-but-full-rank.json"
        self.save(1, [[(0,1)],[(0,1)]], ["1","2"])
        system = json.loads(self.system.read_text(encoding="utf-8"))
        self.rank("--filter")
        proof = json.loads(self.certificate.read_text(encoding="utf-8"))
        result = audit_rank(system,proof)
        self.assertTrue(result["full_column_rank"])
        self.assertFalse(result["consistency_certified"])

    def test_conjugate_gradients_solve_tall_systems_and_single_attempt_keeps_wiedemann(self):
        n = 32
        known = [ORDER-i-2 for i in range(n)]
        values = [[0 if i < n and j > i else ORDER-i-j-1
                   for j in range(n)] for i in range(n+8)]
        system = dict(schema="ecdlp-participant/sieve-linear-system/v2", curve="ss-128", columns=n,
                      rows=[[[j, format(c, "x")] for j, c in enumerate(row)] for row in values],
                      rhs=[format(sum(a*b for a, b in zip(row, known)) % ORDER, "x") for row in values])
        self.system.write_text(json.dumps(system), encoding="utf-8")
        result = self.linear()
        self.assertIn("conjugate gradients verified", result.stderr)
        self.assertEqual(self.independent(system), known)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        self.certificate = self.root / "single-attempt.json"
        result = self.linear("solve", "--attempts", "1")
        self.assertNotIn("conjugate gradients", result.stderr)
        self.assertEqual(self.independent(system), known)
        # A normal-equation candidate cannot certify a contradictory extra row.
        system["rhs"][-1] = format((int(system["rhs"][-1], 16)+1) % ORDER, "x")
        self.system.write_text(json.dumps(system), encoding="utf-8")
        self.certificate = self.root / "inconsistent-cg.json"
        self.linear(ok=False)
        self.assertFalse(self.certificate.exists())

    def unit_certificate(self, work="1000000", curve="ss-36", name="units.json"):
        polynomial, out = self.root / f"{name}-polynomial.json", self.root / name
        self.call("sieve", "select-fp2", "--curve", curve, "--out", polynomial)
        status = self.call("sieve", "unit-maps", "--polynomial", polynomial, "--out", out, "--work", work)
        return out, json.loads(status.stdout)

    def test_native_unit_certificate_has_a_compact_exact_witness_and_normalized_projections(self):
        path, status = self.unit_certificate()
        self.assertTrue(status["unit_maps_certified"])
        self.assertEqual(status["steps"], 508820)
        self.assertFalse(status["complete_nfs"])
        self.assertLess(path.stat().st_size, 4096)
        certificate = json.loads(path.read_text(encoding="utf-8"))
        self.assertTrue(audit_units(certificate)["unit_maps_certified"])
        self.call("sieve", "verify-unit-maps", path)
        before = path.read_bytes()
        self.call("sieve", "unit-maps", "--resume", path, "--out", path, ok=False)
        self.assertEqual(path.read_bytes(), before)
        for coefficients in ("1", "2,3", "-1,2", "-2,1,6"):
            out = self.root / f"projected-{coefficients}.json"
            self.call("sieve", "project-maps", "--unit-maps", path, f"--coefficients={coefficients}", "--out", out)
            projected = json.loads(out.read_text(encoding="utf-8"))
            self.assertTrue(audit_units(projected)["valid"])
            self.call("sieve", "verify-projected-maps", out)
        ell = int(certificate["polynomial"]["subgroup_order"], 16)
        a, b, product = [json.loads((self.root / f"projected-{s}.json").read_text(encoding="utf-8"))["projected"]
                         for s in ("2,3", "-1,2", "-2,1,6")]
        self.assertEqual([(int(x, 16)+int(y, 16)) % ell for x, y in zip(a, b)], [int(x, 16) for x in product])
        rejected = self.root / "zero-projection.json"
        self.call("sieve", "project-maps", "--unit-maps", path, "--coefficients=0", "--out", rejected, ok=False)
        self.assertFalse(rejected.exists())

    def test_unit_prefix_resume_is_immutable_and_incomplete_witnesses_cannot_be_used(self):
        path, status = self.unit_certificate(work="10000", name="prefix.json")
        self.assertFalse(status["unit_maps_certified"])
        before = path.read_bytes()
        self.assertFalse(audit_units(json.loads(before))["unit_maps_certified"])
        out = self.root / "invalid-project.json"
        self.call("sieve", "project-maps", "--unit-maps", path, "--coefficients=2,3", "--out", out, ok=False)
        self.assertFalse(out.exists())
        resumed = self.root / "resumed-units.json"
        result = self.call("sieve", "unit-maps", "--resume", path, "--out", resumed, "--work", "1000000")
        self.assertTrue(json.loads(result.stdout)["unit_maps_certified"])
        self.assertEqual(path.read_bytes(), before)
        self.assertTrue(audit_units(json.loads(resumed.read_text(encoding="utf-8")))["unit_maps_certified"])
        for curve in ("ss-52", "ss-128"):
            prefix, status = self.unit_certificate(work="1000", curve=curve, name=f"{curve}-prefix.json")
            self.assertFalse(status["unit_maps_certified"])
            self.assertFalse(audit_units(json.loads(prefix.read_text(encoding="utf-8")))["period_complete"])
            self.call("sieve", "verify-unit-maps", prefix)

    def test_unit_and_projected_certificate_forgery_fails_independent_verification(self):
        path, _ = self.unit_certificate()
        original = json.loads(path.read_text(encoding="utf-8"))
        for field, value in [("steps", 508821), ("complete", False), ("period_complete", False),
                             ("quadratic_norm", -1), ("quadratic_residue_coefficients", ["0", "0"]),
                             ("polynomial_sha256", "00"*32)]:
            changed = json.loads(json.dumps(original))
            changed[field] = value
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-unit-maps", path, ok=False)
            with self.assertRaises(ValueError):
                audit_units(changed)
        path.write_text(json.dumps(original), encoding="utf-8")
        out = self.root / "projected.json"
        self.call("sieve", "project-maps", "--unit-maps", path, "--coefficients=2,3", "--out", out)
        projected = json.loads(out.read_text(encoding="utf-8"))
        projected["projected"] = ["0", "0"]
        out.write_text(json.dumps(projected), encoding="utf-8")
        self.call("sieve", "verify-projected-maps", out, ok=False)
        with self.assertRaises(ValueError):
            audit_units(projected)

    def test_fixed_unit_witnesses_cover_both_norm_signs_and_projected_map_widths(self):
        for curve, steps, norm in (("ss-36", 508820, 1), ("ss-52", 10275941, -1)):
            path = ROOT / f"fixtures/sieve-unit-maps-{curve}.json"
            certificate = json.loads(path.read_text(encoding="utf-8"))
            self.assertEqual(certificate["steps"], steps)
            self.assertEqual(certificate["quadratic_norm"], norm)
            self.assertTrue(audit_units(certificate)["unit_maps_certified"])
            expected_image = ([0x200b1f8b0,0x4bcbe4747] if curve=="ss-36" else
                              [0x12d9605bab3d4b,0x21d3fe0269d99f])
            self.assertEqual(audit_unit_image(certificate),expected_image)
            self.call("sieve", "verify-unit-maps", path)
            out = self.root / f"{curve}-projected.json"
            self.call("sieve", "project-maps", "--unit-maps", path, "--coefficients=2,3", "--out", out)
            self.assertTrue(audit_units(json.loads(out.read_text(encoding="utf-8")))["valid"])

    def test_modular_coefficients_rectangular_solve_and_strict_legacy_schema(self):
        a, b = ORDER-2, ORDER//2+123
        known = [ORDER-7, ORDER//3+1]
        values = [[a, 1], [1, b], [a+1, b+1]]
        system = dict(schema="ecdlp-participant/sieve-linear-system/v2", curve="ss-128", columns=2,
                      rows=[[[i, format(c, "x")] for i, c in enumerate(row)] for row in values],
                      rhs=[format(sum(x*y for x, y in zip(row, known)) % ORDER, "x") for row in values])
        for filtered in (False, True):
            self.system.write_text(json.dumps(system), encoding="utf-8")
            self.certificate = self.root / f"wide-{filtered}.json"
            self.linear("solve", *( ["--filter"] if filtered else []))
            self.assertEqual(self.independent(system), known)
            self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        self.certificate = self.root / "invalid-wide.json"
        for invalid in ("00", "0x1", "ABC", "-1", format(ORDER, "x")):
            changed = json.loads(json.dumps(system))
            changed["rows"][0][0][1] = invalid
            self.system.write_text(json.dumps(changed), encoding="utf-8")
            self.linear(ok=False)
            self.assertFalse(self.certificate.exists())
        system["schema"] = "ecdlp-participant/sieve-linear-system/v1"
        self.system.write_text(json.dumps(system), encoding="utf-8")
        self.linear(ok=False)

    def test_logarithm_bundle_rebuilds_real_relations_and_has_an_exact_affine_model(self):
        base = self.relation_base()
        relations = self.root / "relations"
        self.collect(relations, "--factor-base", base, "--radius", "32", "--b-max", "32")
        directory = self.root / "logarithms"
        unit_maps = ROOT / "fixtures/sieve-unit-maps-ss-36.json"
        result = self.call("sieve", "build-log-system", "--relations", relations, "--unit-maps", unit_maps, "--directory", directory)
        status = json.loads(result.stdout)
        self.assertGreater(status["equations"], 0)
        self.assertGreater(status["duplicate_rows"], 0)
        self.assertFalse(status["full_field_logs_certified"])
        self.assertTrue(audit_log_system(directory)["valid"])
        self.call("sieve", "verify-log-system", directory)
        self.call("sieve", "build-log-system", "--relations", relations, "--unit-maps", unit_maps, "--directory", directory, ok=False)
        wrong = self.root / "wrong-units"
        self.call("sieve", "build-log-system", "--relations", relations, "--unit-maps", ROOT / "fixtures/sieve-unit-maps-ss-52.json",
                  "--directory", wrong, ok=False)
        self.assertFalse(wrong.exists())
        self.call("sieve", "linear", "--system", directory / "system.json", "--mode", "solve", "--filter", "--out", self.certificate)
        self.call("sieve", "verify-linear", "--system", directory / "system.json", "--certificate", self.certificate)
        system = json.loads((directory / "system.json").read_text(encoding="utf-8"))
        vector = [int(x, 16) for x in json.loads(self.certificate.read_text(encoding="utf-8"))["vector"]]
        ell = int(json.loads(unit_maps.read_text(encoding="utf-8"))["polynomial"]["subgroup_order"], 16)
        self.assertEqual([sum(int(c, 16)*vector[i] for i, c in row) % ell for row in system["rows"]], [int(x, 16) for x in system["rhs"]])
        # A valid affine model is explicitly not a rank certificate or recovered field logarithms.
        system_path = directory / "system.json"
        original = system_path.read_bytes()
        system["rhs"][0] = format((int(system["rhs"][0],16)+1) % ell, "x")
        system_path.write_text(json.dumps(system), encoding="utf-8")
        self.call("sieve", "verify-log-system", directory, ok=False)
        with self.assertRaises(ValueError):
            audit_log_system(directory)
        system_path.write_bytes(original)
        relocated = self.root / "relocated-logarithms"
        directory.rename(relocated)
        self.call("sieve", "verify-log-system", relocated)
        self.assertTrue(audit_log_system(relocated)["valid"])

    def test_multi_source_log_system_combines_special_q_and_portable_rows_with_exact_provenance(self):
        base = self.relation_base()
        first, second = self.root/'rectangular', self.root/'special-q'
        self.collect(first, '--factor-base', base, '--radius', '32', '--b-max', '32')
        entry=json.loads(base.read_text(encoding='utf-8'))['sides'][1]['ordinary'][0]
        self.collect(second, '--factor-base', base, '--radius', '32', '--b-max', '32',
                     '--special-q', str(entry['prime']), '--special-q-root', str(entry['roots'][0]), '--special-q-side', 'quadratic')
        unit = ROOT/'fixtures/sieve-unit-maps-ss-36.json'
        single = self.root/'single'
        self.call('sieve','build-log-system','--relations',first,'--unit-maps',unit,'--directory',single)
        legacy_context = json.loads((single/'log-context.json').read_text(encoding='utf-8'))
        self.assertEqual(legacy_context['schema'],'ecdlp-participant/sieve-log-system/v1')
        self.assertNotIn('aggregation',legacy_context)
        portable = self.root/'portable'
        self.call('sieve','build-log-system','--snapshots',single/'source.json','--unit-maps',unit,'--directory',portable)
        for name in ('source.json','system.json','log-context.json'):
            self.assertEqual((single/name).read_bytes(),(portable/name).read_bytes())
        merged = self.root/'merged'
        self.call('sieve','build-log-system','--relations',first,second,'--snapshots',single/'source.json',
                  '--unit-maps',unit,'--directory',merged)
        self.call('sieve','verify-log-system',merged)
        self.assertTrue(audit_log_system(merged)['valid'])
        source = json.loads((merged/'source.json').read_text(encoding='utf-8'))
        context = json.loads((merged/'log-context.json').read_text(encoding='utf-8'))
        system = json.loads((merged/'system.json').read_text(encoding='utf-8'))
        self.assertEqual(len(source['sources']),3)
        self.assertEqual(context['schema'],'ecdlp-participant/sieve-log-system/v2')
        self.assertEqual(len(context['aggregation']['equation_sources']),len(system['rows']))
        self.assertTrue(any(r['source']==1 for r in context['aggregation']['equation_sources']))
        self.assertFalse(any(r['source']==2 for r in context['aggregation']['equation_sources']))
        self.assertGreater(context['duplicate_rows'],legacy_context['duplicate_rows'])
        self.assertEqual(context['source_rows'],sum(len(s['rows']) for s in source['sources']))
        self.call('sieve','linear','--system',merged/'system.json','--mode','solve','--filter','--out',self.certificate)
        self.call('sieve','verify-linear','--system',merged/'system.json','--certificate',self.certificate)
        # Metadata is reconstructed, including source positions and schema selection.
        path = merged/'log-context.json'
        before = path.read_bytes()
        changes = [dict(context, schema='ecdlp-participant/sieve-log-system/v1')]
        for field in ('source_sha256','equation_sources'):
            changed = json.loads(before)
            changed['aggregation'][field][0] = ('0'*64 if field=='source_sha256' else dict(source=2,row=0))
            changes.append(changed)
        changed = json.loads(before); changed.pop('aggregation'); changes.append(changed)
        for changed in changes:
            path.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','verify-log-system',merged,ok=False)
            with self.assertRaises(ValueError): audit_log_system(merged)
        path.write_bytes(before)
        source_path = merged/'source.json'; original = source_path.read_bytes()
        changed = json.loads(original)
        maps=changed['sources'][1]['rows'][0]['full_maps'][0]
        maps[0]=format(int(maps[0],16)+1,'x')
        source_path.write_text(json.dumps(changed),encoding='utf-8')
        self.call('sieve','verify-log-system',merged,ok=False)
        with self.assertRaises(ValueError): audit_log_system(merged)
        for changed_source in (dict(source,schema='unknown'),dict(source,sources=source['sources'][:1]),
                               dict(source,sources=[]),dict(source,unexpected=True)):
            source_path.write_text(json.dumps(changed_source),encoding='utf-8')
            self.call('sieve','verify-log-system',merged,ok=False)
            with self.assertRaises(ValueError): audit_log_system(merged)
        source_path.write_bytes(original)
        bad = self.root/'bad-snapshot.json'; bad.write_text(json.dumps(changed['sources'][1]),encoding='utf-8')
        for extra in [('--snapshots',bad), ('--snapshots',*([single/'source.json']*65))]:
            output=self.root/'invalid-output'
            self.call('sieve','build-log-system',*extra,'--unit-maps',unit,'--directory',output,ok=False)
            self.assertFalse(output.exists())
        relocated=self.root/'relocated-aggregate'; merged.rename(relocated)
        self.call('sieve','verify-log-system',relocated)
        self.assertTrue(audit_log_system(relocated)['valid'])

    def test_shared_sources_preserve_equations_provenance_and_merge_portable_formats(self):
        base=self.relation_base();relations=self.root/'relations'
        self.collect(relations,'--factor-base',base,'--radius','32','--b-max','32')
        unit=ROOT/'fixtures/sieve-unit-maps-ss-36.json';single=self.root/'single'
        self.call('sieve','build-log-system','--relations',relations,'--unit-maps',unit,'--directory',single)
        source=single/'source.json';legacy=self.root/'legacy';pooled=self.root/'pooled'
        for directory,extra in [(legacy,[]),(pooled,['--compact-sources'])]:
            self.call('sieve','build-log-system',*extra,'--snapshots',source,source,'--unit-maps',unit,'--directory',directory)
            self.call('sieve','verify-log-system',directory)
            self.assertTrue(audit_log_system(directory)['valid'])
        self.assertEqual((legacy/'system.json').read_bytes(),(pooled/'system.json').read_bytes())
        old=json.loads((legacy/'log-context.json').read_text(encoding='utf-8'))
        new=json.loads((pooled/'log-context.json').read_text(encoding='utf-8'))
        self.assertNotEqual(old.pop('source_sha256'),new.pop('source_sha256'))
        self.assertEqual(old,new)
        wire=json.loads((pooled/'source.json').read_text(encoding='utf-8'))
        self.assertEqual(wire['schema'],'ecdlp-participant/sieve-relation-sources/v2')
        self.assertEqual(len(wire['factor_bases']),1)
        self.assertEqual([s['manifest']['factor_base'] for s in wire['sources']],[0,0])
        self.assertLess((pooled/'source.json').stat().st_size,(legacy/'source.json').stat().st_size)
        for index,original in enumerate([legacy,pooled]):
            repacked=self.root/f'repacked-{index}'
            self.call('sieve','build-log-system','--compact-sources','--snapshots',original/'source.json',
                '--unit-maps',unit,'--directory',repacked)
            for name in ['source.json','system.json','log-context.json']:
                self.assertEqual((repacked/name).read_bytes(),(pooled/name).read_bytes())
        many=self.root/'many'
        self.call('sieve','build-log-system','--compact-sources','--snapshots',*([source]*65),
            '--unit-maps',unit,'--directory',many)
        checked=json.loads((many/'source.json').read_text(encoding='utf-8'))
        self.assertEqual(len(checked['sources']),65);self.assertEqual(len(checked['factor_bases']),1)
        self.call('sieve','verify-log-system',many);self.assertTrue(audit_log_system(many)['valid'])
        self.assertEqual((many/'system.json').read_bytes(),(single/'system.json').read_bytes())

    def test_frobenius_q_grids_preserve_exact_equations_on_both_sides(self):
        for curve in ['ss-36','ss-52','ss-128']:
            poly=self.root/f'{curve}-poly.json';base=self.root/f'{curve}-base.json'
            self.call('sieve','select-fp2','--curve',curve,'--out',poly)
            self.call('sieve','build-factor-base','--polynomial',poly,'--bound','10000','--out',base)
            unit=ROOT/('fixtures/sieve-unit-class-ss128.json' if curve=='ss-128' else f'fixtures/sieve-unit-maps-{curve}.json')
            bound=str(min(10**12,int(json.loads(poly.read_text(encoding='utf-8'))['subgroup_order'],16)-1))
            radius,b_max=('16','9') if curve=='ss-128' else ('4','3')
            for side in ['quartic','quadratic']:
                results=[]
                for orbit in [False,True]:
                    batch=self.root/f'{curve}-{side}-{orbit}'
                    status=json.loads(self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,
                        '--side',side,'--q-min','17','--q-max','97','--jobs','4096','--radius',radius,'--b-max',b_max,
                        '--large-primes','2','--large-prime-bound',bound,'--cofactor-work','20000',
                        '--norm-cofactor-seeds',
                        '--workers','2','--seconds','30',*(['--frobenius-q'] if orbit else [])).stdout)
                    self.assertEqual(status['finished_jobs'],status['planned_jobs'])
                    self.assertGreater(status['rows'],0)
                    plan=json.loads((batch/'batch.json').read_text(encoding='utf-8'))
                    self.assertEqual(plan['template']['cofactor_seed'],'norm-v1')
                    self.assertTrue(audit_q_selection(batch,17,97,4096,orbit)['valid'])
                    equations=self.root/f'{curve}-{side}-{orbit}-equations'
                    self.call('sieve','build-log-system','--compact-sources','--batch',batch,'--unit-maps',unit,'--directory',equations)
                    self.call('sieve','verify-log-system',equations)
                    self.assertTrue(audit_log_system(equations)['valid'])
                    if orbit and curve=='ss-36' and side=='quartic':
                        path=equations/'source.json';original=path.read_bytes();wire=json.loads(original)
                        wire['sources'][0]['manifest']['cofactor_seed']='unknown'
                        path.write_text(json.dumps(wire),encoding='utf-8')
                        self.call('sieve','verify-log-system',equations,ok=False)
                        with self.assertRaises(ValueError):audit_log_system(equations)
                        path.write_bytes(original)
                    results.append((status,(equations/'system.json').read_bytes()))
                self.assertLess(results[1][0]['planned_jobs'],results[0][0]['planned_jobs'])
                self.assertEqual(results[0][1],results[1][1],(curve,side))

    def test_frobenius_q_generated_prefix_matches_catalog_and_resume_is_immutable(self):
        base=self.relation_base();plans=[]
        invalid=self.root/'invalid'
        self.call('sieve','collect-batch','--directory',invalid,'--factor-base',base,
            '--large-primes','0','--norm-cofactor-seeds',ok=False)
        self.assertFalse((invalid/'batch.json').exists())
        for generated in [False,True]:
            batch=self.root/f'batch-{generated}'
            self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,'--side','quadratic',
                '--q-min','17','--q-max','1000','--jobs','8','--radius','2','--b-max','3','--large-primes','0',
                '--frobenius-q',*(['--generate-q'] if generated else []))
            self.assertTrue(audit_q_selection(batch,17,1000,8,True)['valid'])
            with self.assertRaises(ValueError):audit_q_selection(batch,17,1000,8)
            original=(batch/'batch.json').read_bytes();plans.append(original)
            self.call('sieve','collect-batch','--directory',batch,'--frobenius-q',ok=False)
            self.assertEqual((batch/'batch.json').read_bytes(),original)
            self.call('sieve','collect-batch','--directory',batch)
            self.assertEqual((batch/'batch.json').read_bytes(),original)
            self.call('sieve','batch-status',batch)
        self.assertEqual(plans[0],plans[1])

    def test_frobenius_q_wide_roots_have_independent_exact_grid_coverage(self):
        poly=self.root/'poly.json';base=self.root/'base.json';batch=self.root/'batch'
        self.call('sieve','select-fp2','--curve','ss-128','--out',poly)
        self.call('sieve','build-factor-base','--polynomial',poly,'--bound','1000','--out',base)
        self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,'--generate-q','--frobenius-q',
            '--side','quadratic','--q-min','34359738467','--q-max','34359738467','--jobs','2',
            '--radius','1','--b-max','1','--large-primes','2','--large-prime-bound','1000000000000','--cofactor-work','1000')
        report=audit_q_selection(batch,34359738467,34359738467,2,True)
        self.assertEqual(report['selected_ideals'],1)
        plan=json.loads((batch/'batch.json').read_text(encoding='utf-8'))
        # A reduced sign-alternative grid must not silently change the proved selection.
        plan['ideals'][0]['basis'][0]=[-v for v in plan['ideals'][0]['basis'][0]]
        (batch/'batch.json').write_text(json.dumps(plan),encoding='utf-8')
        with self.assertRaises(ValueError):audit_q_selection(batch,34359738467,34359738467,2,True)
        self.call('sieve','batch-status',batch,ok=False)

    def test_shared_source_pool_tampering_and_changed_cached_bases_fail_without_publication(self):
        base=self.relation_base();relations=self.root/'relations'
        self.collect(relations,'--factor-base',base,'--radius','32','--b-max','32')
        unit=ROOT/'fixtures/sieve-unit-maps-ss-36.json';directory=self.root/'shared'
        self.call('sieve','build-log-system','--compact-sources','--relations',relations,relations,
            '--unit-maps',unit,'--directory',directory)
        path=directory/'source.json';original=path.read_bytes();wire=json.loads(original)
        changes=[]
        for invalid in [1,True,-1]:
            changed=json.loads(original);changed['sources'][0]['manifest']['factor_base']=invalid;changes.append(changed)
        changed=json.loads(original);changed['factor_bases'].append(changed['factor_bases'][0]);changes.append(changed)
        changed=json.loads(original);changed['factor_bases'].append(changed['factor_bases'][0]);changed['sources'][1]['manifest']['factor_base']=1;changes.append(changed)
        changed=json.loads(original);changed['schema']='ecdlp-participant/sieve-relation-sources/v1';changes.append(changed)
        changed=json.loads(original);changed['factor_bases'][0]['sides'][0]['unexpected']=1;changes.append(changed)
        changed=json.loads(original);maps=changed['sources'][0]['rows'][0]['full_maps'][0];maps[0]=format(int(maps[0],16)+1,'x');changes.append(changed)
        for index,changed in enumerate(changes):
            path.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','verify-log-system',directory,ok=False)
            with self.assertRaises(ValueError):audit_log_system(directory)
            output=self.root/f'invalid-shared-{index}'
            self.call('sieve','build-log-system','--compact-sources','--snapshots',path,
                '--unit-maps',unit,'--directory',output,ok=False)
            self.assertFalse(output.exists())
        path.write_bytes(original)
        from audit_relations import VerifiedFactorBase,prepare
        token=VerifiedFactorBase(wire['factor_bases'][0])
        manifest=wire['sources'][0]['manifest'];manifest['factor_base']=json.loads(json.dumps(wire['factor_bases'][0]))
        manifest['factor_base']['bound']+=1
        with self.assertRaises(ValueError):prepare(manifest,verified_base=token)

    def test_shared_sources_keep_distinct_verified_base_values_in_first_use_order(self):
        base=self.relation_base();small=self.root/'smaller.json'
        self.call('sieve','build-factor-base','--polynomial',self.root/'polynomial.json','--bound','5000','--out',small)
        first,second=self.root/'first',self.root/'second'
        for folder,fb in [(first,base),(second,small)]:self.collect(folder,'--factor-base',fb,'--radius','32','--b-max','32')
        unit=ROOT/'fixtures/sieve-unit-maps-ss-36.json';legacy=self.root/'legacy';pooled=self.root/'pooled'
        for folder,extra in [(legacy,[]),(pooled,['--compact-sources'])]:
            self.call('sieve','build-log-system',*extra,'--relations',first,second,'--unit-maps',unit,'--directory',folder)
        self.assertEqual((legacy/'system.json').read_bytes(),(pooled/'system.json').read_bytes())
        path=pooled/'source.json';raw=path.read_bytes();wire=json.loads(raw)
        self.assertEqual(len(wire['factor_bases']),2)
        self.assertEqual([s['manifest']['factor_base'] for s in wire['sources']],[0,1])
        self.assertTrue(audit_log_system(pooled)['valid']);self.call('sieve','verify-log-system',pooled)
        wire['sources'].reverse();path.write_text(json.dumps(wire),encoding='utf-8')
        self.call('sieve','verify-log-system',pooled,ok=False)
        with self.assertRaises(ValueError):audit_log_system(pooled)
        path.write_bytes(raw)

    def test_previous_native_integer_linear_certificate_keeps_its_original_digest(self):
        self.system.write_bytes((ROOT / "fixtures/sieve-linear-ss128.json").read_bytes())
        self.certificate.write_bytes((ROOT / "fixtures/sieve-linear-ss128-legacy-certificate.json").read_bytes())
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        self.assertEqual(self.independent(json.loads(self.system.read_text(encoding="utf-8"))), [2,3,5,7])

    def test_special_q_batch_parallel_resume_relocation_and_aggregate_match_standalone(self):
        base=self.relation_base(); directory=self.root/'batch'
        status=json.loads(self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,
            '--side','quartic','--jobs','4','--radius','32','--b-max','32','--large-primes','0',
            '--workers','2','--rows','1').stdout)
        self.assertEqual(status['planned_jobs'],4)
        self.assertEqual(status['rows'],4)
        self.assertFalse(status['journals_verified'])
        self.call('sieve','collect-batch','--directory',directory,'--radius','33',ok=False)
        relocated=self.root/'relocated batch';directory.rename(relocated)
        # Resume needs no original polynomial/factor-base inputs.
        base_data=json.loads(base.read_text(encoding='utf-8'))
        base.unlink(); (self.root/'polynomial.json').unlink()
        result=json.loads(self.call('sieve','collect-batch','--directory',relocated,'--workers','3').stdout)
        self.assertEqual(result['finished_jobs'],4)
        checked=json.loads(self.call('sieve','batch-status',relocated).stdout)
        self.assertTrue(checked['journals_verified'])
        self.assertEqual(checked['finished_jobs'],4)
        source_base=self.root/'standalone-base.json';source_base.write_text(json.dumps(base_data),encoding='utf-8')
        before={}
        for index,job in enumerate(checked['jobs']):
            child=relocated/'jobs'/f'{index:06}'
            self.assertTrue(audit_relations(child)['rows']>0)
            before[index]=(child/'relations.bin').read_bytes()
            q=job['special_q']; standalone=self.root/f'standalone-{index}'
            self.collect(standalone,'--factor-base',source_base,'--radius','32','--b-max','32',
                '--special-q',str(q['prime']),'--special-q-root',str(q['root']),'--special-q-side','quartic')
            rows=lambda folder:[r for f in relation_frames(folder) for r in f['rows']]
            self.assertEqual(rows(child),rows(standalone))
        combined=self.root/'combined-batch'
        self.call('sieve','build-log-system','--batch',relocated,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                  '--directory',combined)
        self.assertTrue(audit_log_system(combined)['valid'])
        self.call('sieve','collect-batch','--directory',relocated,'--workers','2')
        for index,raw in before.items(): self.assertEqual((relocated/'jobs'/f'{index:06}'/'relations.bin').read_bytes(),raw)
        # Cache contents never establish completion; stopped status replays journals.
        (relocated/'status.json').write_text('{}',encoding='utf-8')
        self.assertEqual(json.loads(self.call('sieve','batch-status',relocated).stdout)['rows'],checked['rows'])
        child=relocated/'jobs'/'000000'; path=child/'manifest.json'; original=path.read_bytes()
        for mutation in ['radius','base-root','base-entry']:
            changed=json.loads(original)
            if mutation=='radius':changed['radius']+=1
            elif mutation=='base-root':changed['factor_base']['sides'][0]['ordinary'][0]['roots'][0]=0
            else:changed['factor_base']['sides'][0]['ordinary'].pop()
            path.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','collect-batch','--directory',relocated,ok=False)
            self.call('sieve','batch-status',relocated,ok=False)
            rejected=self.root/('reject-child-'+mutation)
            self.call('sieve','build-log-system','--compact-sources','--batch',relocated,
                '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',rejected,ok=False)
            self.assertFalse(rejected.exists())
            for index,raw in before.items():self.assertEqual((relocated/'jobs'/f'{index:06}'/'relations.bin').read_bytes(),raw)
        path.write_bytes(original)
        plan=relocated/'batch.json';original=plan.read_bytes();changed=json.loads(original)
        changed['ideals'][0]['basis'][0][0]+=1;plan.write_text(json.dumps(changed),encoding='utf-8')
        self.call('sieve','collect-batch','--directory',relocated,ok=False)
        plan.write_bytes(original)
        journal=child/'relations.bin';raw=journal.read_bytes();changed=bytearray(raw);changed[-1]^=1;journal.write_bytes(changed)
        self.call('sieve','collect-batch','--directory',relocated,ok=False)
        self.assertEqual(journal.read_bytes(),changed)
        journal.write_bytes(raw)
        # A child killed before initial manifest publication resumes from its plan.
        child=relocated/'jobs'/'000003'
        manifest=(child/'manifest.json').read_bytes()
        (child/'manifest.json').unlink();(child/'relations.bin').unlink()
        (child/'manifest.json.json.tmp').write_bytes(b'{interrupted')
        self.call('sieve','collect-batch','--directory',relocated,'--workers','2')
        self.assertEqual((child/'manifest.json').read_bytes(),manifest)
        self.assertTrue(audit_relations(child)['rows']>0)

    def test_special_q_batch_forced_parent_exit_locks_and_torn_journal_resume(self):
        self.check_batch_crash(self.relation_base(),'running-batch',['--side','quartic'])

    def test_grid_batch_forced_parent_exit_locks_and_torn_journal_resume(self):
        directory=self.check_batch_crash(self.relation_base(),'running-grid',['--grid'])
        checked=audit_grid_batch(directory)
        self.assertGreater(checked['independently_verified_rows'],0)

    def check_batch_crash(self,base,name,selection):
        directory=self.root/name
        command=[str(BINARY),'sieve','collect-batch','--directory',str(directory),'--factor-base',str(base),
            *selection,'--jobs','2','--radius','10000','--b-max','10000','--large-primes','0',
            '--workers','2','--seconds','30','--rows','1000000']
        process=subprocess.Popen(command,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        try:
            limit=time.monotonic()+10
            while not (directory/'status.json').exists():
                if process.poll() is not None: self.fail(process.communicate())
                if time.monotonic()>limit: self.fail('batch did not publish its initial status')
                time.sleep(.02)
            status=json.loads(self.call('sieve','batch-status',directory).stdout)
            self.assertFalse(status['journals_verified'])
            self.call('sieve','collect-batch','--directory',directory,ok=False)
            output=self.root/'busy-batch-export'
            self.call('sieve','build-log-system','--batch',directory,'--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json',
                '--directory',output,ok=False)
            self.assertFalse(output.exists())
            while not any(p.stat().st_size>=40 for p in directory.glob('jobs/*/relations.bin')):
                if process.poll() is not None: self.fail(process.communicate())
                if time.monotonic()>limit:self.fail('batch did not start a native child journal')
                time.sleep(.02)
        finally:
            process.kill();process.communicate(timeout=10)
        result=json.loads(self.call('sieve','collect-batch','--directory',directory,'--workers','2','--rows','1','--seconds','3').stdout)
        self.assertLessEqual(result['planned_jobs'],2)
        # Add a separate partial append only after actual crash recovery completed.
        journal=next(directory.glob('jobs/*/relations.bin'))
        with journal.open('ab') as stream: stream.write(b'\x01')
        self.call('sieve','collect-batch','--directory',directory,'--workers','2','--rows','1','--seconds','3')
        status=json.loads(self.call('sieve','batch-status',directory).stdout)
        self.assertTrue(status['journals_verified'])
        self.assertGreater(status['rows'],0)
        for child in directory.glob('jobs/*'):
            if (child/'relations.bin').exists():audit_relations(child)
        return directory

    def test_special_q_batch_creation_validates_root_catalog_and_bounds_before_publication(self):
        base=self.relation_base()
        for index,extra in enumerate([['--q-min','100','--q-max','50'],['--q-max','10001'],
                ['--radius','1000000','--b-max','1000000'],['--workers','0'],['--jobs','4097'],
                ['--q-min','3','--q-max','3']]):
            directory=self.root/f'invalid-batch-{index}'
            self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,*extra,ok=False)
            self.assertFalse((directory/'batch.json').exists())

    def test_special_q_batch_selects_verified_ideals_above_the_active_factor_base(self):
        base=self.relation_base();expanded=self.root/'expanded.json'
        self.call('sieve','build-factor-base','--polynomial',self.root/'polynomial.json','--bound','20000','--out',expanded)
        directory=self.root/'large-q-batch'
        status=json.loads(self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,
            '--q-factor-base',expanded,'--q-min','10001','--q-max','20000','--jobs','2',
            '--radius','16','--b-max','16','--workers','2','--large-primes','2','--cofactor-work','10000').stdout)
        self.assertEqual(status['finished_jobs'],2)
        for index,job in enumerate(status['jobs']):
            self.assertGreater(job['special_q']['prime'],10000)
            child=directory/'jobs'/f'{index:06}'
            self.assertGreater(audit_relations(child)['rows'],0)
        bad=self.root/'bad-large-q'
        self.call('sieve','collect-batch','--directory',bad,'--factor-base',base,
            '--q-factor-base',expanded,'--q-min','10001','--jobs','1','--large-primes','0',ok=False)
        self.assertFalse((bad/'batch.json').exists())

    def test_generated_q_batches_match_catalog_plans_and_independent_ordered_roots(self):
        base=self.relation_base()
        folders=[]
        for generated in (False,True):
            folder=self.root/('generated' if generated else 'catalog')
            result=self.call('sieve','collect-batch','--directory',folder,'--factor-base',base,
                '--side','quartic','--q-min','3','--q-max','1000','--jobs','4','--radius','32','--b-max','32',
                '--large-primes','0','--workers','2',*(['--generate-q'] if generated else []))
            status=json.loads(result.stdout)
            self.assertEqual(status['finished_jobs'],4)
            checked=audit_q_selection(folder,3,1000,4)
            self.assertEqual(checked['plan_sha256'],status['plan_sha256'])
            folders.append(folder)
        self.assertEqual((folders[0]/'batch.json').read_bytes(),(folders[1]/'batch.json').read_bytes())
        for i in range(4):
            rows=lambda folder:[r for f in relation_frames(folder/'jobs'/f'{i:06}') for r in f['rows']]
            self.assertEqual(rows(folders[0]),rows(folders[1]))
        plan=folders[1]/'batch.json';before=plan.read_bytes()
        for duplicate in (False,True):
            changed=json.loads(before)
            if duplicate:changed['ideals'][1]=changed['ideals'][0]
            else:changed['ideals'][0]['root']=0
            plan.write_text(json.dumps(changed),encoding='utf-8')
            self.call('sieve','batch-status',folders[1],ok=False)
            with self.assertRaises(ValueError):audit_q_selection(folders[1],3,1000,4)
        plan.write_bytes(before)
        self.call('sieve','collect-batch','--directory',folders[1],'--generate-q','--q-min','3','--q-max','1000',ok=False)

    def test_generated_q_above_32_bits_has_independent_prime_root_and_lattice_replay(self):
        base=self.relation_base()
        lo,hi=34359738460,34359739460
        for side,jobs in [('quartic',4),('quadratic',2)]:
            directory=self.root/('wide-generated-'+side)
            result=self.call('sieve','collect-batch','--directory',directory,'--factor-base',base,
                '--generate-q','--q-min',str(lo),'--q-max',str(hi),'--side',side,'--jobs',str(jobs),
                '--radius','1','--b-max','1','--large-primes','2','--large-prime-bound','50000000000',
                '--cofactor-work','1000','--workers','2')
            status=json.loads(result.stdout);self.assertEqual(status['finished_jobs'],jobs)
            checked=audit_q_selection(directory,lo,hi,jobs)
            self.assertEqual(checked['plan_sha256'],status['plan_sha256'])
            for child in (directory/'jobs').iterdir(): audit_relations(child)
            moved=self.root/('moved-wide-'+side);directory.rename(moved)
            self.call('sieve','collect-batch','--directory',moved,'--workers','2')
            self.assertTrue(json.loads(self.call('sieve','batch-status',moved).stdout)['journals_verified'])

    def test_generated_q_limits_and_explicit_selection_refuse_before_publication(self):
        base=self.relation_base()
        cases=[['--generate-q','--q-min','3'],
               ['--generate-q','--q-min','3','--q-max','1000003'],
               ['--generate-q','--q-min','3','--q-max','3'],
               ['--generate-q','--q-min','100000001','--q-max','100001000'],
               ['--generate-q','--q-min','3','--q-max','100','--q-factor-base',str(base)],
               ['--generate-q','--q-min','1000000000000','--q-max','1000000000001']]
        for index,extra in enumerate(cases):
            output=self.root/f'bad-generated-{index}'
            self.call('sieve','collect-batch','--directory',output,'--factor-base',base,*extra,ok=False)
            self.assertFalse((output/'batch.json').exists())

    def relation_base(self):
        polynomial, base = self.root / "polynomial.json", self.root / "base.json"
        self.call("sieve", "select-fp2", "--curve", "ss-36", "--out", polynomial)
        self.call("sieve", "build-factor-base", "--polynomial", polynomial, "--bound", "10000", "--out", base)
        return base

    def collect(self, directory, *extra, ok=True):
        # Existing exact-count cases also test the backward-compatible smooth path.
        if "--factor-base" in extra and "--large-primes" not in extra:
            extra = (*extra, "--large-primes", "0")
        result = self.call("sieve", "collect-relations", "--directory", directory, *extra, ok=ok)
        return json.loads(result.stdout) if ok else result

    def test_relation_collection_resumes_portably_and_is_independently_audited(self):
        base = self.relation_base()
        directory = self.root / "relations"
        first = self.collect(directory, "--factor-base", base, "--radius", "32", "--b-max", "32", "--rows", "1")
        self.assertEqual(first["rows"], 1)
        self.assertEqual(first["stop_reason"], "row_budget")
        self.assertFalse(first["complete_nfs_logarithm_system"])
        self.assertEqual(audit_relations(directory)["rows"], 1)
        self.collect(directory, "--radius", "33", ok=False)
        # Neither the polynomial nor original factor-base file is needed on resume.
        base.unlink()
        (self.root / "polynomial.json").unlink()
        relocated = self.root / "relocated relations"
        directory.rename(relocated)
        job = relocated / "manifest.json"
        job.write_text(json.dumps(json.loads(job.read_text(encoding="utf-8")), sort_keys=True), encoding="utf-8")
        second = self.collect(relocated, "--rows", "2")
        self.assertEqual(second["rows"], 3)
        self.assertGreater(second["next_index"], first["next_index"])
        final = self.collect(relocated)
        self.assertTrue(final["grid_finished"])
        self.assertEqual(final["rows"], 20)
        self.assertEqual(audit_relations(relocated)["rows"], 20)
        self.call("sieve", "verify-relations", relocated)
        original = (relocated / "relations.bin").read_bytes()
        self.collect(relocated)
        self.assertEqual((relocated / "relations.bin").read_bytes(), original)

    def test_relation_collection_has_real_wide_curve_rows_and_independent_maps(self):
        for curve, expected in (("ss-52", 300), ("ss-128", 2)):
            polynomial, base = self.root / f"{curve}.json", self.root / f"{curve}-base.json"
            self.call("sieve", "select-fp2", "--curve", curve, "--out", polynomial)
            self.call("sieve", "build-factor-base", "--polynomial", polynomial, "--bound", "100000", "--out", base)
            directory = self.root / f"{curve}-relations"
            status = self.collect(directory, "--factor-base", base, "--radius", "128", "--b-max", "128")
            self.assertTrue(status["grid_finished"])
            self.assertEqual(status["rows"], expected)
            self.assertEqual(audit_relations(directory)["rows"], expected)
            self.call("sieve", "verify-relations", directory)

    def test_larger_ss_fields_collect_and_replay_five_limb_grids(self):
        for curve in ("ss-320", "ss-384", "ss-512"):
            _, base, _ = self.make_factor_base(curve=curve, bound=257)
            directory = self.root / (curve + "-relations")
            status = self.collect(directory, "--factor-base", base,
                                  "--radius", "8", "--b-max", "16")
            self.assertEqual(status["curve"], curve)
            self.assertTrue(status["grid_finished"])
            self.assertEqual(status["grid_points"], 272)
            self.assertEqual(audit_relations(directory)["rows"], status["rows"])
            self.call("sieve", "verify-relations", directory)

    def test_relation_journal_recovers_torn_tail_but_rejects_complete_corruption(self):
        base = self.relation_base()
        directory = self.root / "relations"
        self.collect(directory, "--factor-base", base, "--radius", "32", "--b-max", "32", "--rows", "1")
        path = directory / "relations.bin"
        original = path.read_bytes()
        path.write_bytes(original + b"\x00\x01\x00\x00torn")
        self.call("sieve", "verify-relations", directory, ok=False)
        with self.assertRaises(ValueError):
            audit_relations(directory)
        self.collect(directory, "--rows", "1")
        recovered = path.read_bytes()
        self.assertTrue(recovered.startswith(original))
        self.assertEqual(audit_relations(directory)["rows"], 2)
        path.write_bytes(recovered[:-1] + bytes([recovered[-1] ^ 1]))
        self.collect(directory, ok=False)
        self.assertEqual(path.read_bytes(), recovered[:-1] + bytes([recovered[-1] ^ 1]))
        with self.assertRaises(ValueError):
            audit_relations(directory)

    def test_relation_math_rejects_rechecksummed_forgery_and_disk_budget_resumes(self):
        base = self.relation_base()
        directory = self.root / "relations"
        self.collect(directory, "--factor-base", base, "--radius", "32", "--b-max", "32", "--rows", "1")
        path = directory / "relations.bin"
        original = path.read_bytes()
        frame = next(relation_frames(directory))
        for field, bad in [("quadratic_denominator_exponent", 0), ("forms", ["7", "11"]),
                           ("quartic_two_exponent", 8), ("full_maps", [["0"]*4, ["0"]*2])]:
            changed = json.loads(json.dumps(frame))
            changed["rows"][0][field] = bad
            payload = json.dumps(changed, separators=(",", ":")).encode()
            size = len(payload).to_bytes(4, "little")
            path.write_bytes(original[:40]+size+payload+hashlib.sha256(original[8:40]+size+payload).digest())
            self.call("sieve", "verify-relations", directory, ok=False)
            with self.assertRaises(ValueError):
                audit_relations(directory)
        path.write_bytes(original)
        self.collect(directory, "--max-bytes", "4096", ok=False)
        self.call("sieve", "verify-relations", directory)
        audit_relations(directory)
        final = self.collect(directory)
        self.assertEqual(final["rows"], 20)
        self.assertTrue(final["grid_finished"])

    def test_relation_time_budget_preserves_a_verified_unfinished_cursor(self):
        base = self.relation_base()
        directory = self.root / "bounded relations"
        start = time.monotonic()
        status = self.collect(directory, "--factor-base", base, "--radius", "1000000", "--b-max", "1000000",
                              "--rows", "1000000", "--seconds", "1")
        self.assertLess(time.monotonic()-start, 10)
        self.assertFalse(status["grid_finished"])
        self.assertGreater(status["next_index"], 0)
        self.assertEqual(status["stop_reason"], "time_budget")
        self.assertEqual(audit_relations(directory)["next_index"], status["next_index"])
        self.call("sieve", "verify-relations", directory)

    def test_large_prime_relations_expand_the_smooth_set_and_resume_with_saved_plan(self):
        base = self.relation_base()
        positions = []
        for count in (1, 2):
            directory = self.root / f"large-{count}"
            first = self.collect(directory, "--factor-base", base, "--radius", "32", "--b-max", "32",
                                 "--large-primes", count, "--rows", "1")
            self.assertEqual(first["rows"], 1)
            self.assertEqual(first["large_primes_per_side"], count)
            for extra in [("--large-primes", count), ("--large-prime-bound", "100000001"), ("--cofactor-work", "200000")]:
                self.collect(directory, *extra, ok=False)
            final = self.collect(directory, "--rows", "1000000")
            self.assertTrue(final["grid_finished"])
            self.assertGreater(final["rows"], 20)
            self.assertEqual(audit_relations(directory)["rows"], final["rows"])
            self.call("sieve", "verify-relations", directory)
            found = set()
            for frame in relation_frames(directory):
                for row in frame["rows"]:
                    found.add(row["index"])
                    for side in row["powers"]:
                        self.assertLessEqual(sum(p["exponent"] for p in side if p["prime"] > 10000), count)
            positions.append(found)
        self.assertLess(positions[0], positions[1])

    def test_triple_large_primes_expand_verified_rows_and_resume_after_relocation(self):
        polynomial,base=self.root/'polynomial.json',self.root/'base.json'
        self.call('sieve','select-fp2','--curve','ss-36','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','10','--out',base)
        rows=[]
        for count in (2,3):
            directory=self.root/f'large-{count}'
            self.collect(directory,'--factor-base',base,'--radius','16','--b-max','16',
                '--large-primes',str(count),'--large-prime-bound','100000','--cofactor-work','100000','--rows','1')
            moved=self.root/f'moved-{count}';directory.rename(moved)
            status=self.collect(moved,'--rows','1000000')
            self.assertTrue(status['grid_finished']);self.assertEqual(status['large_primes_per_side'],count)
            self.assertEqual(audit_relations(moved)['rows'],status['rows'])
            rows.append({r['index']:r for f in relation_frames(moved) for r in f['rows']})
        self.assertLess(set(rows[0]),set(rows[1]))
        for index,row in rows[0].items():self.assertEqual(row,rows[1][index])
        triple=next(r for r in rows[1].values() if (r['a'],r['b'])==(13,8))
        self.assertEqual([(p['prime'],p['exponent']) for p in triple['powers'][0]],[(17,2),(113,1)])
        manifest=json.loads((self.root/'moved-3/manifest.json').read_text())
        manifest['large_primes']['max_per_side']=2
        with self.assertRaises(ValueError):audit_row(triple,prepare_relations(manifest))

    def test_triple_large_primes_count_all_forced_special_q_powers(self):
        polynomial,base=self.root/'polynomial.json',self.root/'base.json'
        self.call('sieve','select-fp2','--curve','ss-36','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','10','--out',base)
        for count in (2,3):
            directory=self.root/f'special-{count}'
            status=self.collect(directory,'--factor-base',base,'--radius','16','--b-max','16',
                '--special-q-side','quartic','--special-q','17','--special-q-root','9',
                '--large-primes',str(count),'--large-prime-bound','100000','--cofactor-work','100000')
            self.assertTrue(status['grid_finished']);audit_relations(directory)
            rows=[r for f in relation_frames(directory) for r in f['rows'] if (r['a'],r['b'])==(13,8)]
            self.assertEqual(len(rows),int(count==3))
            if rows:
                self.assertEqual([(p['prime'],p['exponent']) for p in rows[0]['powers'][0]],[(17,2),(113,1)])
                manifest=json.loads((directory/'manifest.json').read_text())
                manifest['large_primes']['max_per_side']=2
                with self.assertRaises(ValueError):audit_row(rows[0],prepare_relations(manifest))

    def test_triple_large_prime_batches_recover_torn_tails_and_export_checked_equations(self):
        polynomial,base=self.root/'polynomial.json',self.root/'base.json'
        self.call('sieve','select-fp2','--curve','ss-36','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','10','--out',base)
        batch=self.root/'batch'
        self.call('sieve','collect-batch','--directory',batch,'--factor-base',base,'--generate-q',
            '--q-min','17','--q-max','100','--side','quartic','--jobs','4','--quadratic-root','--adaptive-q',
            '--radius','16','--b-max','32','--large-primes','3','--large-prime-bound','100000',
            '--cofactor-work','100000','--rows','1','--workers','2')
        moved=self.root/'moved batch';batch.rename(moved);base.unlink();polynomial.unlink()
        self.call('sieve','collect-batch','--directory',moved,'--rows','1000000','--workers','3')
        status=json.loads(self.call('sieve','batch-status',moved).stdout)
        self.assertEqual(status['finished_jobs'],4);self.assertTrue(status['journals_verified'])
        self.assertEqual(audit_q_selection(moved,17,100,4)['plan_sha256'],status['plan_sha256'])
        path=moved/'jobs/000000/relations.bin';original=path.read_bytes();path.write_bytes(original+b'\x10\x00')
        self.call('sieve','collect-batch','--directory',moved,'--workers','2')
        self.assertEqual(path.read_bytes(),original)
        corrupt=original+b'\xff\xff\xff\x7f';path.write_bytes(corrupt)
        self.call('sieve','collect-batch','--directory',moved,'--workers','2',ok=False)
        self.assertEqual(path.read_bytes(),corrupt)
        path.write_bytes(original)
        for child in (moved/'jobs').iterdir():audit_relations(child)
        output=self.root/'system'
        self.call('sieve','build-log-system','--batch',moved,'--compact-sources','--coalesce-sources',
            '--unit-maps',ROOT/'fixtures/sieve-unit-maps-ss-36.json','--directory',output)
        self.assertTrue(audit_log_system(output)['valid'])

    def test_triple_large_prime_ss128_cofactor_crosses_the_previous_80_bit_cap(self):
        polynomial,base=self.root/'polynomial.json',self.root/'base.json'
        self.call('sieve','select-fp2','--curve','ss-128','--out',polynomial)
        self.call('sieve','build-factor-base','--polynomial',polynomial,'--bound','100000','--out',base)
        collected=[]
        for count in (2,3):
            directory=self.root/f'wide-{count}'
            status=self.collect(directory,'--factor-base',base,'--quadratic-root','--quadratic-exceptions',
                '--radius','16','--b-min','65537','--b-max','65568','--large-primes',str(count),
                '--large-prime-bound','1000000000000','--cofactor-work','1000000')
            self.assertTrue(status['grid_finished']);audit_relations(directory)
            collected.append({r['index']:r for f in relation_frames(directory) for r in f['rows']})
        self.assertLess(set(collected[0]),set(collected[1]))
        for index,row in collected[0].items():self.assertEqual(row,collected[1][index])
        row=collected[1][594]
        self.assertNotIn(594,collected[0]);self.assertEqual((row['a'],row['b']),(23078,65555))
        large=[p for p in row['powers'][1] if p['prime']>100000]
        self.assertEqual(sum(p['exponent'] for p in large),3)
        self.assertEqual(math.prod(p['prime']**p['exponent'] for p in large),16985521396735392045488771)
        self.assertGreater(16985521396735392045488771,2**80)

    def test_large_prime_limits_and_default_sampling_budget_reject_without_false_relations(self):
        base = self.relation_base()
        for i, extra in enumerate([("--large-primes", "4"), ("--large-primes", "0", "--cofactor-work", "1"),
                                   ("--large-primes", "2", "--large-prime-bound", "10000"),
                                   ("--large-primes", "2", "--large-prime-bound", str(0xffffffcdd)),
                                   ("--large-primes", "2", "--cofactor-work", "0")]):
            directory = self.root / f"invalid-large-{i}"
            self.collect(directory, "--factor-base", base, *extra, ok=False)
            self.assertFalse((directory / "manifest.json").exists())
        directory = self.root / "default-large"
        # Call directly to exercise the CLI's default two-prime plan.
        result = self.call("sieve", "collect-relations", "--directory", directory, "--factor-base", base,
                           "--radius", "32", "--b-max", "32", "--cofactor-work", "1")
        status = json.loads(result.stdout)
        self.assertEqual(status["large_primes_per_side"], 2)
        self.assertEqual(status["large_prime_bound"], 100000000)
        self.assertEqual(status["rows"], 20)  # Every unresolved candidate is rejected; smooth rows survive.
        self.assertEqual(audit_relations(directory)["rows"], 20)

    def test_large_prime_cofactor_deadline_saves_verifiable_progress(self):
        base = self.relation_base()
        directory = self.root / "bounded cofactors"
        start = time.monotonic()
        status = self.collect(directory, "--factor-base", base, "--radius", "1000000", "--b-max", "1000000",
                              "--large-primes", "2", "--rows", "1000000", "--seconds", "1")
        self.assertLess(time.monotonic()-start, 10)
        self.assertEqual(status["stop_reason"], "time_budget")
        self.assertFalse(status["grid_finished"])
        self.assertGreater(status["next_index"], 0)
        self.assertEqual(audit_relations(directory)["next_index"], status["next_index"])
        self.call("sieve", "verify-relations", directory)

    def test_legacy_relation_journal_from_the_previous_native_client_keeps_its_identity(self):
        fixture = json.loads((ROOT / "fixtures/sieve-relations-legacy.json").read_text(encoding="utf-8"))
        self.assertEqual(fixture["source_commit"], "dfb37e86bb150aead31cfc686642ff0606726d6f")
        directory = self.root / "legacy relations"
        directory.mkdir()
        (directory / "manifest.json").write_text(json.dumps(fixture["manifest"]), encoding="utf-8")
        path = directory / "relations.bin"
        original = bytes.fromhex(fixture["journal_hex"])
        path.write_bytes(original)
        before = audit_relations(directory)
        self.assertEqual(before["rows"], 1)
        self.call("sieve", "verify-relations", directory)
        after = self.collect(directory, "--rows", "1")
        self.assertEqual(after["large_primes_per_side"], 0)
        self.assertGreater(after["next_index"], before["next_index"])
        self.assertTrue(path.read_bytes().startswith(original))
        self.assertEqual(audit_relations(directory)["rows"], after["rows"])

    def test_ss128_large_prime_certification_handles_even_auxiliary_integers(self):
        # This exact first b-row panicked before the empty-trial-list fix:
        # a wide residue's Pocklington proof introduces even n-1 auxiliaries.
        polynomial, base = self.root / "ss128.json", self.root / "ss128-base.json"
        self.call("sieve", "select-fp2", "--curve", "ss-128", "--out", polynomial)
        self.call("sieve", "build-factor-base", "--polynomial", polynomial, "--bound", "100000", "--out", base)
        directory = self.root / "ss128-large"
        status = self.collect(directory, "--factor-base", base, "--radius", "128", "--b-max", "1", "--large-primes", "2")
        self.assertTrue(status["grid_finished"])
        self.assertEqual(status["next_index"], 257)
        self.assertEqual(audit_relations(directory)["rows"], status["rows"])
        self.call("sieve", "verify-relations", directory)

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="ecdlp sieve '")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.system = self.root / "system.json"
        self.certificate = self.root / "certificate.json"

    def call(self, *args, ok=True, timeout=30):
        result = subprocess.run([str(BINARY), *map(str, args)], capture_output=True,
                                text=True, encoding="utf-8", timeout=timeout)
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
        return result

    def save(self, columns, rows, rhs=None):
        system = dict(schema="ecdlp-participant/sieve-linear-system/v1", curve="ss-128",
                      columns=columns, rows=rows, rhs=rhs)
        self.system.write_text(json.dumps(system), encoding="utf-8")
        return system

    def linear(self, mode="solve", *extra, ok=True):
        return self.call("sieve", "linear", "--system", self.system, "--out", self.certificate,
                         "--mode", mode, *extra, ok=ok)

    def independent(self, system):
        cert = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertEqual(cert["schema"], "ecdlp-participant/sieve-linear-certificate/v1")
        digest = hashlib.sha256(json.dumps(system, separators=(",", ":")).encode()).hexdigest()
        self.assertEqual(cert["system_sha256"], digest)
        self.assertEqual(cert["curve"], system["curve"])
        vector = [int(s, 16) for s in cert["vector"]]
        self.assertEqual(len(vector), system["columns"])
        self.assertTrue(all(0 <= x < ORDER for x in vector))
        if cert["mode"] == "kernel":
            self.assertTrue(any(vector))
            rhs = [0]*len(system["rows"])
        else:
            rhs = [int(s, 16) for s in system["rhs"]]
        self.assertEqual([sum(vector[j]*(int(c,16) if isinstance(c,str) else c) for j, c in row) % ORDER for row in system["rows"]], rhs)
        return vector

    def test_fixture_certificate_tampering_and_immutable_output(self):
        self.system.write_bytes((ROOT / "fixtures/sieve-linear-ss128.json").read_bytes())
        system = json.loads(self.system.read_text(encoding="utf-8"))
        self.linear()
        self.assertEqual(self.independent(system), [2, 3, 5, 7])
        original = self.certificate.read_bytes()
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        self.linear(ok=False)
        self.assertEqual(self.certificate.read_bytes(), original)
        for field, value in [("vector", ["0"]*4), ("vector", ["0"]), ("system_sha256", "00"*32),
                             ("curve", "ecdlp-80"), ("schema", "future")]:
            altered = json.loads(original)
            altered[field] = value
            self.certificate.write_text(json.dumps(altered), encoding="utf-8")
            self.call("sieve", "verify-linear", "--system", self.system,
                      "--certificate", self.certificate, ok=False)
        self.certificate.write_bytes(original)
        system["rows"][0][0][1] += 1
        self.system.write_text(json.dumps(system), encoding="utf-8")
        self.call("sieve", "verify-linear", "--system", self.system,
                  "--certificate", self.certificate, ok=False)
        # It cannot be mistaken for the participant proof schema.
        self.call("verify", self.certificate, ok=False)

    def test_scaled_sparse_solve_has_the_known_unique_solution(self):
        n = 512
        rows = [[(i, 2), (i, 7), (i, -7)] + ([(i+1, -1)] if i+1 < n else []) for i in range(n)]
        rhs = [format(i if i+1 < n else 2*n, "x") for i in range(n)]
        system = self.save(n, rows, rhs)
        self.linear()
        self.assertEqual(self.independent(system), list(range(1, n+1)))
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)

    def test_rectangular_kernel_and_zero_vector_rejection(self):
        n = 64
        rows = [[(i, 1), (i+1, -1)] for i in range(n-1)]
        system = self.save(n, rows)
        self.linear("kernel")
        vector = self.independent(system)
        self.assertEqual(len(set(vector)), 1)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        certificate = json.loads(self.certificate.read_text(encoding="utf-8"))
        certificate["vector"] = ["0"]*n
        self.certificate.write_text(json.dumps(certificate), encoding="utf-8")
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate, ok=False)

    def test_invalid_system_and_exhaustion_write_nothing(self):
        original = dict(schema="ecdlp-participant/sieve-linear-system/v1", curve="ss-128",
                        columns=2, rows=[[[0, 1]], [[1, 1]]], rhs=["1", "2"])
        for field, value in [("schema", "future"), ("columns", 200001),
                             ("rows", [[[2, 1]], []]), ("rhs", ["01", "2"]),
                             ("rhs", [format(ORDER, "x"), "2"]), ("rhs", ["1"])]:
            bad = original | {field: value}
            self.system.write_text(json.dumps(bad), encoding="utf-8")
            self.linear(ok=False)
            self.assertFalse(self.certificate.exists())
        self.save(2, [[], []], ["1", "0"])
        result = self.linear("solve", "--attempts", "2", ok=False)
        self.assertIn("does not prove inconsistency", result.stderr)
        self.assertFalse(self.certificate.exists())
        self.save(2, [[(0, 1)], [(1, 1)]])
        self.linear("kernel", "--attempts", "2", ok=False)
        self.assertFalse(self.certificate.exists())

    def test_deadline_stops_an_unfinished_computation_without_a_certificate(self):
        n = 10000
        self.save(n, [[(i, 2)] + ([(i+1, -1)] if i+1 < n else []) for i in range(n)],
                  [format(i if i+1 < n else 2*n, "x") for i in range(n)])
        start = time.monotonic()
        result = self.linear("solve", "--seconds", "1", ok=False)
        self.assertIn("stopped before a verified result", result.stderr)
        self.assertLess(time.monotonic()-start, 10)
        self.assertFalse(self.certificate.exists())

    def filter_stats(self, result):
        lines = [s.removeprefix("Sparse filter: ") for s in result.stderr.splitlines()
                 if s.startswith("Sparse filter: ")]
        self.assertEqual(len(lines), 1, result.stderr)
        return json.loads(lines[0])

    def test_filter_eliminates_a_sparse_solve_and_lifts_the_unique_original_answer(self):
        n = 512
        rows = [[(i, 2), (i, 7), (i, -7)] + ([(i+1, -1)] if i+1 < n else []) for i in range(n)]
        rhs = [format(i if i+1 < n else 2*n, "x") for i in range(n)]
        system = self.save(n, rows, rhs)
        self.linear()
        original = self.certificate.read_bytes()
        self.certificate = self.root / "filtered.json"
        result = self.linear("solve", "--filter")
        self.assertEqual(self.independent(system), list(range(1, n+1)))
        filtered = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertEqual(filtered["vector"], json.loads(original)["vector"])
        self.assertEqual(filtered["system_sha256"], json.loads(original)["system_sha256"])
        self.assertEqual(filtered["attempts"], 0)
        self.assertEqual(filtered["matrix_applications"], 1)
        stats = self.filter_stats(result)
        self.assertTrue(stats["used"])
        self.assertEqual(stats["core_columns"], 0)
        self.assertEqual(stats["core_rows"], 0)
        self.assertEqual(stats["singletons"], n)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)

    def test_filtered_rectangular_kernel_reconstructs_modular_pivot_divisions(self):
        n = 128
        system = self.save(n, [[(i, 2), (i+1, -3)] for i in range(n-1)])
        result = self.linear("kernel", "--filter")
        self.independent(system)
        stats = self.filter_stats(result)
        self.assertEqual(stats["free_columns"], 1)
        self.assertEqual(stats["core_columns"], 0)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)

    def test_filtered_affine_systems_reject_contradictions_and_preserve_rectangular_cores(self):
        system = self.save(2, [[(0, 1), (1, 2)], [(0, 2), (1, 4)]], ["5", "a"])
        self.linear("solve", "--filter")
        self.independent(system)
        self.certificate = self.root / "fallback.json"
        system = self.save(4, [[(0, 1), (1, 1)], [(0, 1), (1, 2)],
                               [(0, 2), (1, 3)], [(0, 3), (1, 4)], []],
                           ["3", "5", "8", "b", "0"])
        result = self.linear("solve", "--filter")
        self.independent(system)
        stats = self.filter_stats(result)
        self.assertTrue(stats["used"])
        self.assertEqual((stats["core_rows"], stats["core_columns"]), (4, 2))
        self.certificate = self.root / "contradiction.json"
        self.save(2, [[(0, 1), (1, 2)], [(0, 2), (1, 4)]], ["5", "b"])
        result = self.linear("solve", "--filter", ok=False)
        self.assertIn("inconsistent zero row", result.stderr)
        self.assertFalse(self.certificate.exists())
        self.save(2, [[(0, 1)], [(1, 1)]])
        result = self.linear("kernel", "--filter", ok=False)
        self.assertIn("trivial kernel", result.stderr)
        self.assertFalse(self.certificate.exists())

    def test_filtered_degree_three_affine_merge_reconstructs_every_original_equation(self):
        rows = [[(j, 1) for j in range(4) if j != i] for i in range(4)]
        expected = [2, 3, 5, 7]
        rhs = [format(sum(value for j, value in enumerate(expected) if j != i), 'x')
               for i in range(4)]
        system = self.save(4, rows, rhs)
        result = self.linear('solve', '--filter')
        stats = self.filter_stats(result)
        self.assertGreater(stats['degree_three'], 0)
        self.assertLessEqual(stats['peak_nonzeros'], 2 * stats['original_nonzeros'])
        self.assertEqual(self.independent(system), expected)
        self.call('sieve', 'verify-linear', '--system', self.system,
                  '--certificate', self.certificate)

    def test_filtered_unfinished_core_honors_the_same_deadline(self):
        n = 10000
        self.save(n, [[(i, 4), ((i+1) % n, -1), ((i+2) % n, -1),
                       ((i+3) % n, -1)] for i in range(n)], ["1"]*n)
        start = time.monotonic()
        result = self.linear("solve", "--filter", "--seconds", "1", ok=False)
        self.assertIn("stopped before a verified result", result.stderr)
        self.assertLess(time.monotonic()-start, 10)
        self.assertFalse(self.certificate.exists())

    def test_native_polynomial_selection_is_independently_verified_for_every_ss_curve(self):
        fixture = ROOT / "fixtures/sieve-fp2-ss128.json"
        self.call("sieve", "verify-fp2", fixture)
        self.assertTrue(audit_polynomial(json.loads(fixture.read_text(encoding="utf-8")))["valid"])
        for curve in ("ss-36", "ss-52", "ss-68", "ss-128", "ss-192", "ss-224", "ss-256", "ss-320", "ss-384", "ss-512"):
            path = self.root / (curve+".json")
            self.call("sieve", "select-fp2", "--curve", curve, "--out", path)
            certificate = json.loads(path.read_text(encoding="utf-8"))
            report = audit_polynomial(certificate)
            self.assertEqual(report["curve"], curve)
            self.assertLessEqual(report["maximum_coefficient_bits"], (report["characteristic_bits"]+1)//2+1)
            self.call("sieve", "verify-fp2", path)
            original = path.read_bytes()
            self.call("sieve", "select-fp2", "--curve", curve, "--out", path, ok=False)
            self.assertEqual(path.read_bytes(), original)
            self.call("verify", path, ok=False)

    def test_polynomial_invariants_unknown_fields_and_unsupported_curves_fail_closed(self):
        path = self.root / "polynomial.json"
        self.call("sieve", "select-fp2", "--out", path)
        original = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(original["curve"], "ss-128")
        for pointer, value in [("schema", "future"), ("method", "future"), ("curve", "ss-52"),
                               ("characteristic", "3"), ("subgroup_order", "1"),
                               ("quadratic_constant", 1), ("sqrt_2c", "0"), ("resultant", "1"),
                               ("f/0", "2"), ("g/1", "0"), ("common_factor/1", "1"),
                               ("lattice_basis/0/1", "0"), ("root_in_pairing_field/1", "0"),
                               ("unknown", "value")]:
            changed = json.loads(json.dumps(original))
            parts = pointer.split("/")
            target = changed
            for part in parts[:-1]:
                target = target[int(part)] if isinstance(target, list) else target[part]
            target[int(parts[-1]) if isinstance(target, list) else parts[-1]] = value
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-fp2", path, ok=False)
            with self.assertRaises(ValueError):
                audit_polynomial(changed)
        for curve in ("ecdlp-80", "bn254", "bls12-381"):
            destination = self.root / (curve+".json")
            self.call("sieve", "select-fp2", "--curve", curve, "--out", destination, ok=False)
            self.assertFalse(destination.exists())
        path.write_bytes(b" "*65537)
        self.call("sieve", "verify-fp2", path, ok=False)

    def make_factor_base(self, curve="ss-128", bound=257):
        polynomial = self.root / (curve+"-polynomial.json")
        base = self.root / (curve+"-factor-base.json")
        self.call("sieve", "select-fp2", "--curve", curve, "--out", polynomial)
        result = self.call("sieve", "build-factor-base", "--polynomial", polynomial,
                           "--bound", bound, "--out", base)
        status = json.loads(result.stdout.splitlines()[0])
        return polynomial, base, status

    def test_factor_base_complete_ordinary_coverage_and_self_contained_reordered_json(self):
        fixture = ROOT / "fixtures/sieve-factor-base-ss128-257.json"
        self.call("sieve", "verify-factor-base", fixture)
        self.assertTrue(audit_factor_base(json.loads(fixture.read_text(encoding="utf-8")), brute_force=True)["valid"])
        for curve in ("ss-36", "ss-52", "ss-68", "ss-128", "ss-192", "ss-224", "ss-256", "ss-320", "ss-384", "ss-512"):
            polynomial, path, status = self.make_factor_base(curve)
            data = json.loads(path.read_text(encoding="utf-8"))
            report = audit_factor_base(data, brute_force=True)
            self.assertEqual(status["ordinary_ideals"], report["ordinary_ideals"])
            self.assertEqual(status["exceptional_primes"], report["exceptional_primes"])
            self.assertFalse(status["complete_nfs_factor_base"])
            original = path.read_bytes()
            self.call("sieve", "build-factor-base", "--polynomial", polynomial,
                      "--bound", "1000", "--out", path, ok=False)
            self.assertEqual(path.read_bytes(), original)
            self.call("verify", path, ok=False)
            polynomial.rename(polynomial.with_suffix(".saved"))

            def reorder(value):
                if isinstance(value, dict):
                    return {key: reorder(item) for key, item in reversed(list(value.items()))}
                if isinstance(value, list):
                    return [reorder(item) for item in value]
                return value

            changed = reorder(data)
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-factor-base", path)
            self.assertTrue(audit_factor_base(changed, brute_force=True)["valid"])

    def test_factor_base_omissions_bad_prime_roots_composites_and_forged_metadata_fail(self):
        _, path, _ = self.make_factor_base("ss-36")
        original = json.loads(path.read_text(encoding="utf-8"))

        def missing_root(data):
            data["sides"][0]["ordinary"][0]["roots"].pop()

        def invalid_root(data):
            data["sides"][0]["ordinary"][0]["roots"][0] = 4294967295

        def missing_prime(data):
            data["sides"][0]["ordinary"].pop(0)

        def duplicate_prime(data):
            data["sides"][0]["ordinary"].insert(0, data["sides"][0]["ordinary"][0])

        def composite_prime(data):
            data["sides"][0]["ordinary"][0]["prime"] = 15

        def omitted_exception(data):
            data["sides"][0]["exceptional"].clear()

        def nonmonic_root(data):
            side = data["sides"][1]
            side["exceptional"] = [entry for entry in side["exceptional"] if entry["prime"] != 3]
            side["ordinary"].append(dict(prime=3, roots=[0]))
            side["ordinary"].sort(key=lambda entry: entry["prime"])

        mutations = [missing_root, invalid_root, missing_prime, duplicate_prime, composite_prime,
                     omitted_exception, nonmonic_root, lambda p: p.update(schema="future"),
                     lambda p: p.update(coverage="complete-maximal-order"),
                     lambda p: p.update(polynomial_sha256="00"*32),
                     lambda p: p.update(bound=1000001), lambda p: p.update(unknown=True),
                     lambda p: p["polynomial"]["g"].__setitem__(1, "0")]
        for mutate in mutations:
            changed = json.loads(json.dumps(original))
            mutate(changed)
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-factor-base", path, ok=False)
            with self.assertRaises(ValueError):
                audit_factor_base(changed)

    def test_larger_factor_base_is_verified_beyond_small_proof_file_limits(self):
        _, path, status = self.make_factor_base(bound=10000)
        self.assertGreater(path.stat().st_size, 65536)
        report = audit_factor_base(json.loads(path.read_text(encoding="utf-8")))
        self.assertEqual(status["ordinary_ideals"], report["ordinary_ideals"])
        self.call("sieve", "verify-factor-base", path)

    def test_native_schirokauer_maps_are_independently_verified_for_every_ss_curve(self):
        fixture = ROOT / "fixtures/sieve-schirokauer-ss128.json"
        self.call("sieve", "verify-schirokauer", fixture)
        self.assertTrue(audit_schirokauer(json.loads(fixture.read_text(encoding="utf-8")))["valid"])
        for curve in ("ss-36", "ss-52", "ss-68", "ss-128", "ss-192", "ss-224", "ss-256", "ss-320", "ss-384", "ss-512"):
            polynomial = self.root / (curve+"-polynomial.json")
            path = self.root / (curve+"-maps.json")
            self.call("sieve", "select-fp2", "--curve", curve, "--out", polynomial)
            self.call("sieve", "schirokauer", "--polynomial", polynomial, "--coefficients=1,-2", "--out", path)
            data = json.loads(path.read_text(encoding="utf-8"))
            report = audit_schirokauer(data)
            self.assertEqual(report["full_vector_dimensions"], [4, 2])
            self.assertFalse(report["unit_basis_certified"])
            self.call("sieve", "verify-schirokauer", path)
            original = path.read_bytes()
            self.call("sieve", "schirokauer", "--polynomial", polynomial, "--coefficients=1,-2", "--out", path, ok=False)
            self.assertEqual(path.read_bytes(), original)
            self.call("verify", path, ok=False)

    def test_ss224_wide_schirokauer_relations_replay_independently(self):
        _, base, _ = self.make_factor_base(curve="ss-224", bound=100000)
        directory = self.root / "ss224-relations"
        output = self.call(
            "sieve", "collect-relations", "--factor-base", base,
            "--directory", directory, "--radius", "32", "--b-max", "32",
            "--large-primes", "3", "--large-prime-bound", "1000000000000",
            "--quadratic-exceptions", "--sieve-first", "quadratic",
            "--seconds", "30", "--rows", "1000", timeout=60,
        )
        status = json.loads(output.stdout.splitlines()[-1])
        self.assertEqual(status["curve"], "ss-224")
        self.assertGreater(status["rows"], 0)
        self.assertTrue(audit_relations(directory)["valid"])
        self.call("sieve", "verify-relations", directory)

    def test_schirokauer_nonunits_and_malformed_vectors_fail_without_saving(self):
        polynomial = self.root / "polynomial.json"
        path = self.root / "maps.json"
        self.call("sieve", "select-fp2", "--out", polynomial)
        order = int(json.loads(polynomial.read_text(encoding="utf-8"))["subgroup_order"], 16)
        for coefficients in ("0", str(order), "00", "1,1,1,1,1,1,1,1"):
            self.call("sieve", "schirokauer", "--polynomial", polynomial, "--coefficients="+coefficients, "--out", path, ok=False)
            self.assertFalse(path.exists())
        self.call("sieve", "schirokauer", "--polynomial", polynomial, "--coefficients=1,-2", "--out", path)
        original = json.loads(path.read_text(encoding="utf-8"))
        for mutate in [lambda p: p.update(method="unverified"), lambda p: p.update(polynomial_sha256="00"),
                       lambda p: p["sides"][0].update(full_vector=["00"]*4),
                       lambda p: p["sides"][0].update(exponent="1"),
                       lambda p: p["sides"][1].update(class_number_upper_bound="1"),
                       lambda p: p["sides"][1].update(unit_rank=0),
                       lambda p: p["sides"][1].update(unit_rank=True),
                       lambda p: p["sides"][0].update(degree=4.0), lambda p: p.update(coefficients=["0"]),
                       lambda p: p.update(unknown=True)]:
            changed = json.loads(json.dumps(original))
            mutate(changed)
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-schirokauer", path, ok=False)
            with self.assertRaises(ValueError):
                audit_schirokauer(changed)


    def test_native_cofactorization_checks_primes_splits_and_a_wide_prime_proof(self):
        fixture = ROOT / "fixtures/sieve-cofactor-m127.json"
        self.call("sieve", "verify-cofactor", fixture)
        self.assertTrue(audit_cofactor(json.loads(fixture.read_text(encoding="utf-8")))["complete"])
        for index, (number, expected) in enumerate([
            (1, []), (2**255, [(2, 255)]), (2**64-1, [(3, 1), (5, 1), (17, 1), (257, 1), (641, 1), (65537, 1), (6700417, 1)]),
            (1000000007*1000000009, [(1000000007, 1), (1000000009, 1)]), (2**127-1, [(2**127-1, 1)])]):
            path = self.root / f"cofactor-{index}.json"
            result = self.call("sieve", "cofactor", "--number", number, "--work", "10000000", "--out", path)
            self.assertTrue(json.loads(result.stdout)["complete"])
            certificate = json.loads(path.read_text(encoding="utf-8"))
            self.assertTrue(audit_cofactor(certificate)["complete"])
            self.assertEqual([(int(f["prime"]), f["exponent"]) for f in certificate["factors"]], expected)
            self.call("sieve", "verify-cofactor", path)
            self.call("verify", path, ok=False)
            before = path.read_bytes()
            self.call("sieve", "cofactor", "--number", number, "--out", path, ok=False)
            self.assertEqual(before, path.read_bytes())

    def test_cofactor_budgeted_resume_preserves_progress_and_saved_splits(self):
        number = 2**20*125*1000000007*1000000009
        previous = None
        for index, budget in enumerate([0, 20, 10000, 10000000]):
            path = self.root / f"partial-{index}.json"
            args = ("--number", number) if previous is None else ("--resume", previous)
            old = previous.read_bytes() if previous else None
            self.call("sieve", "cofactor", *args, "--work", budget, "--out", path)
            certificate = json.loads(path.read_text(encoding="utf-8"))
            report = audit_cofactor(certificate)
            self.assertLessEqual(certificate["work_used"], budget)
            self.assertEqual(int(certificate["number"]), number)
            if previous:
                self.assertEqual(previous.read_bytes(), old)
            if index == 0:
                self.assertFalse(report["complete"])
                self.assertEqual(certificate["unresolved"], [str(number)])
            previous = path
        self.assertTrue(report["complete"])
        self.assertTrue(certificate["splits"])
        before = previous.read_bytes()
        self.call("sieve", "cofactor", "--resume", previous, "--out", previous, ok=False)
        self.assertEqual(before, previous.read_bytes())

    def test_cofactor_tampering_and_unproved_wide_factors_fail_independent_checks(self):
        original = json.loads((ROOT / "fixtures/sieve-cofactor-m127.json").read_text(encoding="utf-8"))
        for mutate in [lambda p: p.update(number="3"), lambda p: p.update(complete=False),
                       lambda p: p.update(remainder="2"), lambda p: p.update(unknown=True),
                       lambda p: p["factors"][0].update(exponent=True),
                       lambda p: p["prime_proofs"][-1].update(proof={"method": "deterministic-mr64"}),
                       lambda p: p["prime_proofs"][-1]["proof"]["divisors"][0].update(witness="1"),
                       lambda p: p["prime_proofs"][-1]["proof"]["divisors"][0].update(prime="99991"),
                       lambda p: p.update(splits=[{"number": "15", "divisor": "4"}])]:
            changed = json.loads(json.dumps(original))
            mutate(changed)
            path = self.root / "tampered.json"
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-cofactor", path, ok=False)
            with self.assertRaises(ValueError):
                audit_cofactor(changed)
            self.call("sieve", "cofactor", "--resume", path, "--out", self.certificate, ok=False)
            self.assertFalse(self.certificate.exists())
        for number in [0, -1, "00", "01", "+1", 2**256]:
            self.call("sieve", "cofactor", "--number="+str(number), "--out", self.certificate, ok=False)
            self.assertFalse(self.certificate.exists())

    def test_cofactor_wall_budget_returns_verified_incomplete_progress(self):
        # Both factors are large primes; a one-second rho run must remain partial.
        number = (2**127-1)*(2**89-1)
        started = time.monotonic()
        self.call("sieve", "cofactor", "--number", number, "--method", "rho", "--seconds", "1", "--work", "1000000000", "--out", self.certificate)
        self.assertLess(time.monotonic()-started, 10)
        certificate = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertFalse(audit_cofactor(certificate)["complete"])
        self.assertEqual(certificate["stop_reason"], "time-limit")
        self.call("sieve", "verify-cofactor", self.certificate)

    def test_ecm_stage_two_is_required_and_resume_can_change_factor_methods(self):
        # This seed's first SplitMix64 output is 4, selecting Suyama sigma=10.
        # After stage one the independent affine test proves orders 419 and 821.
        # Neither small-prime continuation nor B2=200 can find the factor;
        # B2=500 must use the baby/giant difference for 419=2*210-1.
        number = 10007*10009
        previous = None
        for bound, complete in ((200, False), (500, True)):
            path = self.root / f"ecm-{bound}.json"
            self.call("sieve", "cofactor", "--number", number, "--method", "ecm", "--trial-bound", "2",
                      "--ecm-b1", "10", "--ecm-b2", bound, "--ecm-curves", "1",
                      "--seed", "13510664003579583317", "--work", "100000", "--out", path)
            certificate = json.loads(path.read_text(encoding="utf-8"))
            self.assertEqual(audit_cofactor(certificate)["complete"], complete)
            self.call("sieve", "verify-cofactor", path)
            if complete:
                self.assertEqual([(int(f["prime"]), f["exponent"]) for f in certificate["factors"]], [(10007, 1), (10009, 1)])
            else:
                self.assertEqual(certificate["unresolved"], [str(number)])
                previous = path
        before = previous.read_bytes()
        path = self.root / "resumed-with-rho.json"
        self.call("sieve", "cofactor", "--resume", previous, "--method", "rho", "--work", "100000", "--out", path)
        self.assertTrue(audit_cofactor(json.loads(path.read_text(encoding="utf-8")))["complete"])
        self.assertEqual(previous.read_bytes(), before)

    def test_pminus1_stage_two_recovers_an_exact_proved_factor_on_resume(self):
        # For p=211, p-1=2*3*5*7. Stage one through B1=5 misses
        # the factor; stage two's extra prime 7 finds it.
        number = 211 * 1009
        partial = self.root / "pminus1-partial.json"
        self.call("sieve", "cofactor", "--number", number, "--method", "p-1",
                  "--trial-bound", "2", "--ecm-b1", "5", "--ecm-b2", "5",
                  "--work", "100000", "--out", partial)
        before = partial.read_bytes()
        self.assertFalse(audit_cofactor(json.loads(before))["complete"])
        complete = self.root / "pminus1-complete.json"
        self.call("sieve", "cofactor", "--resume", partial, "--method", "p-1",
                  "--trial-bound", "2", "--ecm-b1", "5", "--ecm-b2", "11",
                  "--work", "100000", "--out", complete)
        certificate = json.loads(complete.read_text(encoding="utf-8"))
        self.assertTrue(audit_cofactor(certificate)["complete"])
        self.assertEqual([(int(f["prime"]), f["exponent"]) for f in certificate["factors"]],
                         [(211, 1), (1009, 1)])
        self.call("sieve", "verify-cofactor", complete)
        self.assertEqual(partial.read_bytes(), before)

    def test_ecm_limits_reject_invalid_plans_and_keep_budgeted_progress(self):
        for extra in [("--ecm-b1", "1"), ("--ecm-b1", "100", "--ecm-b2", "99"),
                      ("--ecm-b2", "1000001"), ("--ecm-curves", "0"), ("--ecm-curves", "4097"), ("--method", "unknown")]:
            self.call("sieve", "cofactor", "--number", "100160063", "--out", self.certificate, *extra, ok=False)
            self.assertFalse(self.certificate.exists())
        self.call("sieve", "cofactor", "--number", "100160063", "--method", "ecm", "--trial-bound", "2",
                  "--work", "32", "--out", self.certificate)
        certificate = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertFalse(audit_cofactor(certificate)["complete"])
        self.assertLessEqual(certificate["work_used"], 32)
        self.assertEqual(certificate["stop_reason"], "work-limit")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args, rest = parser.parse_known_args()
    BINARY = args.binary.resolve(strict=True)
    unittest.main(argv=[__file__, *rest])
