"""Run commands at once that leave each other room: `python3 tools/beside.py A B + C D`.

What one of them says appears when it ends, so nothing mixes. A failure stops nothing else and
fails the whole.
"""
from concurrent.futures import ThreadPoolExecutor
import subprocess as sp
import sys
import threading
import time

TALK = threading.Lock()


def together(*jobs, **options):
    """Each job is a list of commands that build on each other, so it ends with the first failure."""
    def work(commands):
        for command in commands:
            started = time.monotonic()
            done = sp.run(command, stdout=sp.PIPE, stderr=sp.STDOUT, **options)
            with TALK:
                print("+", *command, flush=True)
                sys.stdout.buffer.write(done.stdout)
                print(f"Exit {done.returncode} after {time.monotonic() - started:.1f} s", flush=True)
            if done.returncode:
                return " ".join(map(str, command))

    with ThreadPoolExecutor(len(jobs)) as pool:
        failed = [name for name in pool.map(work, jobs) if name]
    if failed:
        raise ValueError("failed: " + ", ".join(failed))


if __name__ == "__main__":
    commands = [[]]
    for word in sys.argv[1:]:
        if word == "+":
            commands.append([])
        else:
            commands[-1].append(word)
    together(*([command] for command in commands))
