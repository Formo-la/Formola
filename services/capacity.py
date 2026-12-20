"""Reproduce HOST-03 scenario arithmetic. Estimates, never a usage receipt."""
import argparse
from decimal import Decimal, ROUND_CEILING
from math import ceil


def over(volume, included):
    return max(0, volume - included) / 1_000_000


def monthly(workspaces):
    # 30 days. Include account, preflight, publication and maintenance calls.
    relay = 30 * (24 + 12) + 8 + 22
    worker = workspaces * (relay + 90 + 70 + 5 * 2)
    objects = workspaces * (relay * 2 + 90 + 70 + 5 * 5 + 5)
    cpu = worker * 5
    duration = objects * 0.040 * 0.128
    reads = objects * 10
    writes = 11_000 * workspaces
    gb = 8 * workspaces / 1000
    transfer = workspaces * 12928 * 1024 / 1e9
    amount = (
        5
        + over(worker, 10_000_000) * 0.30
        + over(cpu, 30_000_000) * 0.02
        + ceil(over(objects, 1_000_000)) * 0.15
        + ceil(over(duration, 400_000)) * 12.50
        + ceil(over(reads, 25_000_000_000)) * 0.001
        + ceil(over(writes, 50_000_000))
        + max(0, gb - 5) * 0.20
    )
    print(workspaces, worker, objects, cpu, duration, reads, writes, gb, round(transfer, 3), round(amount, 2))
    return round(amount, 2)


def funding(provider, workspaces, payers, monthly_fixed, minutes_per_workspace, hourly_cost):
    """Net monthly receipts needed per paying workspace. All currencies USD."""
    if not 0 < payers <= workspaces or workspaces > 250_000:
        raise ValueError("Require 1 <= paying workspaces <= total workspaces <= 250000")
    if not all(0 <= v <= 1_000_000_000 for v in [monthly_fixed, minutes_per_workspace, hourly_cost]):
        raise ValueError("Use nonnegative whole units up to one billion")
    support = Decimal(minutes_per_workspace) * workspaces * hourly_cost / 60
    total = Decimal(str(provider)) + monthly_fixed + support
    return (total / payers).quantize(Decimal("0.01"), rounding=ROUND_CEILING)


def scenario():
    parser = argparse.ArgumentParser(description="Illustrative 30-day funding, no price or service changes.")
    parser.add_argument("--funding", nargs=5, type=int,
                        metavar=("TOTAL", "PAYING", "FIXED_USD", "MINUTES_PER_WORKSPACE", "HOURLY_USD"))
    args = parser.parse_args()
    if args.funding is None:
        return False
    try:
        funding(0, *args.funding)
    except ValueError as error:
        parser.error(str(error))
    provider = monthly(args.funding[0])
    print("Required net USD per paying workspace", funding(provider, *args.funding))
    return True


if __name__ == "__main__":
    print("workspaces requests objects CPU_ms GB_seconds reads writes storage_GB traffic_GB paid_USD")
    if scenario():
        raise SystemExit(0)
    # Support covers the entire cohort. Only payers finance the fixed bill.
    if (funding(5, 20, 4, 100, 6, 60) != Decimal("56.25")
            or funding(5, 20, 3, 0, 0, 0) != Decimal("1.67")):
        raise SystemExit("funding mismatch")
    for n, expected in [(20, 5), (10_000, 85.12), (250_000, 3356.20)]:
        if monthly(n) != expected:
            raise SystemExit("scenario mismatch")
    # Free daily headroom before exhaustion. Storage is a stock, not a daily allowance.
    slots = 20
    relay_calls = slots * (1000 + 250 + 150)
    actual = [
        relay_calls + 10000 + 8000 + 5000,
        2 * relay_calls + 12000 + 12000,
        slots * (90000 + 40000 + 10000) + 10 * relay_calls + 500000 * 2,
        slots * (1300 + 1400 + 500) + 10000 + 6000,
        (192 * slots + 300) * 1048576 / 1e9,
        80000 * 0.128 * 0.040,
    ]
    for name, used, cap in zip(
        ["requests", "objects", "reads", "writes", "storage_GB", "GB_seconds"],
        actual, [100000, 100000, 5000000, 100000, 5, 13000], strict=True,
    ):
        print(name, "used", used, "left", round(cap - used, 6), "over 85% hold", used > 0.85 * cap)
