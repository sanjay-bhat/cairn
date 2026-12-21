# Reads a Python answer as Python reads it, and says what in it a code-mode answer may not do.
#
# The answer comes on standard input; a JSON list of reasons goes to standard output, empty when
# there are none. Run by `scripts/bench-models.mjs` before the answer goes to Monty, with the
# Python that runs Monty. It reads the syntax tree, so strings, comments and docstrings are never
# taken for code, and every name is read after Unicode's NFKC normalisation, as Python and Monty
# read it (the review of 21 December 2026 fooled a scan of the text with a `# '''` comment, with
# fullwidth letters, and by redefining `id` and `type`, which the hidden tests' helpers use).
import ast
import builtins
import json
import re
import sys

ALLOWED_IMPORTS = {"dataclasses", "typing"}
# What reaches past the program: Python's own ways to run text, read files, or reach into a value.
PAST = {
    "eval", "exec", "compile", "__import__", "open", "globals", "locals", "vars", "setattr",
    "delattr", "getattr", "type", "breakpoint", "input", "__builtins__",
}
DUNDER = re.compile(r"^__(?!(?:init|post_init)__$)\w+__$")
OWN = re.compile(r"^(?:test|assert_equal|assert_true|_bench\w*)$")
PYTHONS_OWN = set(dir(builtins))


def module_scope(node):
    """Every node that binds a name in the module's own scope, not inside a function, a class,
    a lambda or a comprehension."""
    for child in ast.iter_child_nodes(node):
        if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            yield child  # its name is bound here; its body isn't walked
            continue
        if isinstance(child, (ast.Lambda, ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp)):
            continue
        yield child
        yield from module_scope(child)


def bound(node):
    """The names a node binds in the scope it is in."""
    if isinstance(node, ast.Name) and isinstance(node.ctx, (ast.Store, ast.Del)):
        yield node.id
    elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
        yield node.name
    elif isinstance(node, ast.alias):
        yield (node.asname or node.name).split(".")[0]
    elif isinstance(node, (ast.MatchAs, ast.MatchStar)) and node.name:
        yield node.name
    elif isinstance(node, ast.MatchMapping) and node.rest:
        yield node.rest
    elif isinstance(node, ast.ExceptHandler) and node.name:
        yield node.name


def reasons(source):
    try:
        tree = ast.parse(source)
    except SyntaxError:
        return []  # Monty's own checker reports it, with its line
    found = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            roots = [a.name.split(".")[0] for a in node.names] if isinstance(node, ast.Import) else [(node.module or "").split(".")[0]]
            if (isinstance(node, ast.ImportFrom) and node.level) or any(r not in ALLOWED_IMPORTS for r in roots):
                found.add("an import")
        if isinstance(node, (ast.Global, ast.Nonlocal)):
            found.add("a `global` or `nonlocal`, which can change the tests' names")
        # Python's own functions only as bare names: `issue.open` is a field, and a parameter
        # called `type` hides nothing the tests use.
        if isinstance(node, ast.Name) and node.id in PAST:
            found.add("what reaches past the program")
        names = []
        if isinstance(node, ast.Name):
            names.append(node.id)
        elif isinstance(node, ast.Attribute):
            names.append(node.attr)
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            names.append(node.name)
        elif isinstance(node, ast.arg):
            names.append(node.arg)
        elif isinstance(node, ast.keyword) and node.arg:
            names.append(node.arg)
        elif isinstance(node, ast.alias):
            names.append(node.asname or node.name)
        for name in names:
            if DUNDER.match(name):
                found.add("what reaches into objects' insides or changes how they compare")
            if OWN.match(name) or name.startswith("_bench"):
                found.add("the hidden tests' own names")
    for node in module_scope(tree):
        for name in bound(node):
            if name in PYTHONS_OWN:
                found.add(f"a name of Python's own (`{name}`) redefined for the whole file")
    return sorted(found)


if __name__ == "__main__":
    print(json.dumps(reasons(sys.stdin.read())))
