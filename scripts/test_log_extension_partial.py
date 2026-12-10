"""Independent small-field checks for partial-rank log auditing."""
import random
import unittest

from audit_log_extension import partial_rank_values


class PartialRankAuditTests(unittest.TestCase):
    def test_unique_coordinates_match_all_affine_solutions(self):
        rng=random.Random(0x54cafe)
        modulus=5
        columns=tuple(range(4))
        known=(0,1,2,3)
        checked=0
        for _ in range(250):
            rows=[]
            for _ in range(rng.randrange(1,5)):
                coefficients=[rng.randrange(modulus) for _ in columns]
                rhs=sum(a*x for a,x in zip(coefficients,known))%modulus
                rows.append(coefficients+[rhs])
            try:
                determined,candidate=partial_rank_values(rows,columns,modulus)
            except ValueError:  # Dependent rows cannot be a pivot witness.
                continue
            checked+=1
            possible=[set() for _ in columns]
            for encoded in range(modulus**len(columns)):
                trial=[];value=encoded
                for _ in columns:
                    trial.append(value%modulus);value//=modulus
                if all(sum(a*x for a,x in zip(row,trial))%modulus==row[-1] for row in rows):
                    for set_,value in zip(possible,trial):set_.add(value)
            self.assertTrue(all(possible))
            self.assertTrue(all(sum(a*candidate.get(i,0) for i,a in enumerate(row[:-1]))%modulus==row[-1]
                                for row in rows))
            self.assertEqual(determined,{i:next(iter(values)) for i,values in enumerate(possible)
                                         if len(values)==1})
        self.assertGreater(checked,100)

    def test_dependent_pivots_are_rejected(self):
        with self.assertRaisesRegex(ValueError,'dependent'):
            partial_rank_values([[1,1,0,0,2],[2,2,0,0,4]],tuple(range(4)),5)


if __name__=='__main__':
    unittest.main()
