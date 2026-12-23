"""Run commands at once that leave each other room: `python3 tools/beside.py A B + C D`.

What each one says appears when it ends, so nothing mixes. A failure stops nothing else and fails
the whole.
"""
from concurrent.futures import ThreadPoolExecutor
import subprocess as sp
import sys
import threading
import time

TALK = threading.Lock()


def together(*commands, **options):
    """Returns what each of them said."""
    def run(command):
        started = time.monotonic()
        try:
            done = sp.run(command, stdout=sp.PIPE, stderr=sp.STDOUT, **options)
        except sp.TimeoutExpired as late:
            done = sp.CompletedProcess(command, "too late", late.output or b"")
        with TALK:
            print("+", *command, flush=True)
            sys.stdout.buffer.write(done.stdout)
            print(f"Exit {done.returncode} after {time.monotonic() - started:.1f} s", flush=True)
        return done

    with ThreadPoolExecutor(len(commands)) as pool:
        ended = list(pool.map(run, commands))
    failed = [" ".join(map(str, done.args)) for done in ended if done.returncode]
    if failed:
        raise ValueError("failed: " + ", ".join(failed))
    return [done.stdout.decode(errors="replace") for done in ended]


if __name__ == "__main__":
    commands = [[]]
    for word in sys.argv[1:]:
        if word == "+":
            commands.append([])
        else:
            commands[-1].append(word)
    together(*commands)
