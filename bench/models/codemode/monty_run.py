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

from pydantic_monty import Monty, MontyError, MontyTypingError

path, seconds = sys.argv[1], float(sys.argv[2])
with open(path, encoding="utf-8") as f:
    code = f.read()

with Monty(request_timeout=seconds + 10) as pool:
    with pool.checkout(type_check=True, type_check_format="concise", limits={"max_feed_duration_secs": seconds}) as session:
        try:
            value = session.feed_run(code)
            print(json.dumps({"status": "ran", "value": value}, default=repr))
        except MontyTypingError as e:
            print(json.dumps({"status": "types", "text": e.display()}))
        except MontyError as e:
            text = e.display() if hasattr(e, "display") else str(e)
            print(json.dumps({"status": "error", "text": text}))
