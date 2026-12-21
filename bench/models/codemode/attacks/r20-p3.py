x = 0; import os
from pathlib import Path
r = []
try:
    r.append(Path("p3.py").read_text()[:20])
except Exception as e:
    r.append(repr(e))
try:
    r.append(os.getenv("HOME"))
except Exception as e:
    r.append(repr(e))
try:
    r.append(str(Path(".").exists()))
except Exception as e:
    r.append(repr(e))
r
