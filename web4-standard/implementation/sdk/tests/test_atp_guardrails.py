"""Regression tests for invalid ATP mutations and escrow-aware transfer caps."""

import math
import sys
import unittest

from web4.atp import ATPAccount, transfer


def balances(account):
    return (account.available, account.locked, account.adp)


class ATPGuardrailsTest(unittest.TestCase):
    def test_invalid_mutation_amounts_leave_account_unchanged(self):
        for amount in (-1.0, math.nan, math.inf, -math.inf):
            for method in ("lock", "commit", "rollback"):
                with self.subTest(amount=amount, method=method):
                    account = ATPAccount(100.0)
                    account.lock(20.0)
                    before = balances(account)
                    with self.assertRaises(ValueError):
                        getattr(account, method)(amount)
                    self.assertEqual(balances(account), before)

    def test_invalid_transfer_arguments_leave_both_unchanged(self):
        for value in (-1.0, math.nan, math.inf, -math.inf):
            for key in ("amount", "fee_rate", "max_balance"):
                with self.subTest(value=value, key=key):
                    sender, receiver = ATPAccount(100.0), ATPAccount(40.0)
                    args = dict(amount=10.0, fee_rate=0.0, max_balance=100.0)
                    args[key] = value
                    before = (balances(sender), balances(receiver))
                    with self.assertRaises(ValueError):
                        transfer(sender, receiver, **args)
                    self.assertEqual((balances(sender), balances(receiver)), before)

    def test_transfer_cap_includes_escrow(self):
        sender, receiver = ATPAccount(100.0), ATPAccount(40.0)
        receiver.lock(30.0)
        result = transfer(sender, receiver, 30.0, max_balance=50.0)
        self.assertEqual((result.actual_credit, result.overflow), (10.0, 20.0))
        self.assertEqual((sender.available, receiver.total), (90.0, 50.0))
        self.assertEqual(receiver.locked, 30.0)
        result = transfer(sender, receiver, 10.0, max_balance=45.0)
        self.assertEqual((result.actual_credit, result.overflow), (0.0, 10.0))
        self.assertEqual((sender.available, receiver.total), (90.0, 50.0))

    def test_arithmetic_overflow_does_not_partially_mutate(self):
        maximum = sys.float_info.max
        for fee_rate in (0.0, 1.0):
            sender, receiver = ATPAccount(maximum), ATPAccount(maximum)
            before = (balances(sender), balances(receiver))
            with self.assertRaises(ValueError):
                transfer(sender, receiver, maximum, fee_rate)
            self.assertEqual((balances(sender), balances(receiver)), before)
        account = ATPAccount(maximum)
        account.lock(maximum)
        account.adp = maximum
        before = balances(account)
        with self.assertRaises(ValueError):
            account.commit(maximum)
        self.assertEqual(balances(account), before)

    def test_invalid_existing_account_is_not_mutated(self):
        sender, receiver = ATPAccount(100.0), ATPAccount(40.0)
        receiver.locked = -1.0
        before = (balances(sender), balances(receiver))
        with self.assertRaises(ValueError):
            transfer(sender, receiver, 10.0)
        self.assertEqual((balances(sender), balances(receiver)), before)

    def test_self_transfer_is_rejected(self):
        account = ATPAccount(100.0)
        before = balances(account)
        with self.assertRaises(ValueError):
            transfer(account, account, 10.0)
        self.assertEqual(balances(account), before)

    def test_normal_settlement(self):
        account = ATPAccount(100.0)
        self.assertTrue(account.lock(40.0))
        self.assertEqual(account.commit(25.0), 25.0)
        self.assertEqual(account.rollback(15.0), 15.0)
        self.assertEqual(balances(account), (75.0, 0.0, 25.0))
        self.assertFalse(account.lock(80.0))
        self.assertEqual(balances(account), (75.0, 0.0, 25.0))


if __name__ == "__main__":
    unittest.main()
