import importlib.util
import random
import unittest
from pathlib import Path


spec = importlib.util.spec_from_file_location(
    "diagnose_log_rank", Path(__file__).with_name("diagnose_log_rank.py")
)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def dense_rank(matrix, modulus):
    work = [row[:] for row in matrix]
    rank = 0
    for column in range(len(work[0])):
        pivot = next(
            (i for i in range(rank, len(work)) if work[i][column] % modulus), None
        )
        if pivot is None:
            continue
        work[rank], work[pivot] = work[pivot], work[rank]
        scale = pow(work[rank][column] % modulus, -1, modulus)
        work[rank] = [value * scale % modulus for value in work[rank]]
        for i in range(rank + 1, len(work)):
            factor = work[i][column]
            work[i] = [
                (a - factor * b) % modulus
                for a, b in zip(work[i], work[rank])
            ]
        rank += 1
        if rank == len(work):
            break
    return rank


class RankDiagnosticTests(unittest.TestCase):
    def test_sparse_elimination_matches_independent_dense_oracle(self):
        rng = random.Random(6139)
        for _ in range(100):
            rows = rng.randint(1, 12)
            columns = rng.randint(1, 12)
            matrix = [
                [rng.randrange(-20, 21) for _ in range(columns)]
                for _ in range(rows)
            ]
            terms = [
                [[j, value] for j, value in enumerate(row) if value]
                for row in matrix
            ]
            selected = set(rng.sample(range(columns), rng.randrange(columns + 1)))
            actual, _ = module.row_rank(terms, selected, 101, 1000)
            reordered, _ = module.row_rank(
                terms, selected, 101, 1000, module.pivot_order(terms, selected)
            )
            if selected:
                expected = dense_rank(
                    [[row[j] for j in sorted(selected)] for row in matrix], 101
                )
            else:
                expected = 0
            self.assertEqual(actual, expected)
            self.assertEqual(reordered, expected)

    def test_duplicate_terms_and_hex_coefficients(self):
        terms = [[[0, 3], [0, -3], [1, "a"], [1, 4]]]
        self.assertEqual(module.reduced_row(terms[0], {0, 1}, 101), {1: 14})
        self.assertEqual(module.row_rank(terms, {0, 1}, 101, 100), (1, 1))

    def test_entry_budget_fails_closed(self):
        with self.assertRaisesRegex(ValueError, "budget exceeded"):
            module.row_rank([[[0, 1], [1, 1]]], {0, 1}, 101, 1)

    def test_expired_deadline_fails_closed(self):
        with self.assertRaisesRegex(TimeoutError, "time budget expired"):
            module.row_rank([[[0, 1]]], {0}, 101, 10, deadline=0)

    def test_auxiliary_projection_counts_only_protected_constraints(self):
        context = {
            "unit_maps": {
                "schema": "ecdlp-participant/sieve-unit-class/v1",
                "source": {"manifest": {"factor_base": {"polynomial": {
                    "curve": "ss-128", "subgroup_order": "65"
                }}}},
            },
            "columns": [
                {"kind": "ideal", "prime": 17},
                {"kind": "ideal", "prime": 19},
                {"kind": "ideal", "prime": 100003},
            ],
        }
        system = {
            "schema": "ecdlp-participant/sieve-linear-system/v1",
            "curve": "ss-128", "columns": 3,
            "rows": [
                [[0, 1], [2, 1]],
                [[1, 1], [2, 1]],
                [[2, 1]],
            ],
        }
        result = module.analyze(system, context, 100000, 3, 100, 4)
        self.assertEqual(result["row_rank"], 3)
        self.assertEqual(result["auxiliary_rank"], 1)
        self.assertEqual(result["independent_protected_constraints"], 2)
        self.assertEqual(result["target_columns_minus_analyzed_rank"], 2)
        prefix = module.analyze(system, context, 100000, 1, 100, 4)
        self.assertFalse(prefix["complete_input"])
        self.assertEqual(prefix["rows_analyzed"], 1)
        self.assertEqual(prefix["rows_total"], 3)
        bound = module.analyze(system, context, 100000, 3, 100, 4,
                               upper_bound_only=True)
        self.assertEqual(bound["auxiliary_rank"], 1)
        self.assertEqual(bound["independent_protected_constraints_upper_bound"], 2)
        self.assertEqual(bound["analyzed_target_columns_deficit_lower_bound"], 2)
        self.assertTrue(bound["complete_input"])
        prefix_bound = module.analyze(system, context, 100000, 1, 100, 4,
                                      upper_bound_only=True)
        self.assertFalse(prefix_bound["complete_input"])
        self.assertEqual(prefix_bound["independent_protected_constraints_upper_bound"], 0)

    def test_upper_bound_covers_exact_protected_rank(self):
        rng = random.Random(6140)
        context = {
            "unit_maps": {
                "schema": "ecdlp-participant/sieve-unit-class/v1",
                "source": {"manifest": {"factor_base": {"polynomial": {
                    "curve": "ss-128", "subgroup_order": "65"
                }}}},
            },
            "columns": [
                {"kind": "ideal", "prime": 17 + i} for i in range(4)
            ] + [
                {"kind": "ideal", "prime": 100003 + i} for i in range(4)
            ],
        }
        for _ in range(100):
            rows = [
                [[j, value] for j in range(8)
                 if (value := rng.randrange(-3, 4))]
                for _ in range(rng.randrange(1, 13))
            ]
            system = {
                "schema": "ecdlp-participant/sieve-linear-system/v1",
                "curve": "ss-128", "columns": 8, "rows": rows,
            }
            exact = module.analyze(system, context, 100000, len(rows), 1000, 4)
            bound = module.analyze(system, context, 100000, len(rows), 1000,
                                   4, upper_bound_only=True)
            self.assertLessEqual(
                exact["independent_protected_constraints"],
                bound["independent_protected_constraints_upper_bound"],
            )


if __name__ == "__main__":
    unittest.main()
