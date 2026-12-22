"""Runs one file in Monty (pydantic/monty), the code-mode comparison's Python arm (decision 0090).

    tests/monty/.venv/bin/python bench/models/codemode/monty_run.py <file.py> <seconds>

The file is type-checked by Monty's bundled `ty` before it runs, as a host using Monty for code
mode would have it, and runs in Monty's sandboxed worker with its time limited. One line of JSON
says what happened: `{"status": "types", "text": ...}` for type errors, `{"status": "error",
"text": ...}` for a failure while running, or `{"status": "ran", "value": ...}` with the value of
the file's last expression.
"""

import json
import sys

from pydantic_monty import ExternalModule, Monty, MontyError, MontyTypingError

path, seconds = sys.argv[1], float(sys.argv[2])
with open(path, encoding="utf-8") as f:
    code = f.read()

# The stand-ins' logs, kept here, outside the sandbox: a log can be added to and read, never
# taken from, so nothing a program runs in Monty can wipe what a test reads (decision 0095).
LOGS: dict[int, dict[str, list[str]]] = {}


def new_key() -> int:
    key = len(LOGS) + 1
    LOGS[key] = {}
    return key


def note(key: int, log: str, entry: str) -> None:
    if key in LOGS:
        LOGS[key].setdefault(log, []).append(str(entry))


def read(key: int, log: str) -> list[str]:
    return list(LOGS.get(key, {}).get(log, []))


BENCH_HOST = ExternalModule(
    {"new_key": new_key, "note": note, "read": read},
    stubs="def new_key() -> int: ...\ndef note(key: int, log: str, entry: str) -> None: ...\ndef read(key: int, log: str) -> list[str]: ...\n",
)

with Monty(request_timeout=seconds + 10) as pool:
    with pool.checkout(type_check=True, type_check_format="concise", limits={"max_feed_duration_secs": seconds}, external_modules={"bench_host": BENCH_HOST}) as session:
        try:
            value = session.feed_run(code)
            print(json.dumps({"status": "ran", "value": value}, default=repr))
        except MontyTypingError as e:
            print(json.dumps({"status": "types", "text": e.display()}))
        except MontyError as e:
            text = e.display() if hasattr(e, "display") else str(e)
            print(json.dumps({"status": "error", "text": text}))
