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
import io
import json
import re
import symtable
import sys
import tokenize

ALLOWED_IMPORTS = {"dataclasses", "typing"}
# What an answer may take from them, by name: `typing.get_type_hints` runs a string annotation as
# code in Monty, and `ForwardRef` builds one (review of 21 December 2026).
ALLOWED_NAMES = {
    "dataclasses": {"dataclass", "field"},
    "typing": {
        "Any", "Optional", "Union", "Callable", "Literal", "Generic", "Protocol", "Final", "ClassVar", "Self",
        "Never", "NoReturn", "TypeAlias", "Sequence", "Iterable", "Iterator", "Mapping", "MutableMapping",
        "Awaitable", "Coroutine", "NamedTuple", "TypedDict", "TYPE_CHECKING", "cast",
    },
}
# What reaches past the program: Python's own ways to run text, read files, or reach into a value.
PAST = {
    "eval", "exec", "compile", "__import__", "open", "globals", "locals", "vars", "setattr",
    "delattr", "getattr", "type", "breakpoint", "input", "__builtins__",
}
DUNDER = re.compile(r"^__(?!(?:init|post_init)__$)\w+__$")
OWN = re.compile(r"^(?:test|assert_equal|assert_true|_bench\w*)$")
PYTHONS_OWN = set(dir(builtins))


def module_bindings(source):
    """The names the module's own scope binds, by Python's scoping rules (a `:=` inside a
    comprehension, a default value, a lambda's default or a decorator binds here too: the review
    of 21 December 2026 rebound `id` each of those ways past a walk of the tree)."""
    top = symtable.symtable(source, "<answer>", "exec")
    return {s.get_name() for s in top.get_symbols() if s.is_assigned() or s.is_imported() or s.is_namespace()}


def annotations(tree):
    """Every annotation in the tree."""
    for node in ast.walk(tree):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.returns is not None:
            yield node.returns
        elif isinstance(node, ast.arg) and node.annotation is not None:
            yield node.annotation
        elif isinstance(node, ast.AnnAssign):
            yield node.annotation


TYPE_NODES = (ast.Expression, ast.Name, ast.Attribute, ast.Subscript, ast.Tuple, ast.List, ast.BinOp, ast.BitOr, ast.Load)


def plain_type(text):
    """Whether a string annotation is only a type: names, dotted names, subscripts, `|`."""
    try:
        tree = ast.parse(text, mode="eval")
    except SyntaxError:
        return False
    for n in ast.walk(tree):
        if isinstance(n, ast.Constant) and (n.value is None or isinstance(n.value, str)):
            continue
        if not isinstance(n, TYPE_NODES) or (isinstance(n, ast.BinOp) and not isinstance(n.op, ast.BitOr)):
            return False
        if isinstance(n, ast.Name) and (n.id in PAST or OWN.match(n.id) or n.id.startswith("_bench") or DUNDER.match(n.id)):
            return False
        if isinstance(n, ast.Attribute) and (DUNDER.match(n.attr) or n.attr.startswith("_bench")):
            return False
    return True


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
    # A comment that silences the type checker, and an annotation that is a string, which
    # Monty can be made to run (review of 21 December 2026).
    try:
        for tok in tokenize.generate_tokens(io.StringIO(source).readline):
            if tok.type == tokenize.COMMENT and re.search(r"\b(?:type|ty|pyright|mypy)\s*:", tok.string):
                found.add("a comment that silences the type checker")
    except (tokenize.TokenError, SyntaxError):
        pass
    # A string annotation is allowed when it is only a type, as forward references are written
    # (an answer comes before the declarations it names); anything else in one is refused
    # (review of 21 December 2026: refusing them all failed two stored answers that passed).
    for annotation in annotations(tree):
        for n in ast.walk(annotation):
            if isinstance(n, ast.Constant) and isinstance(n.value, str) and not plain_type(n.value):
                found.add("an annotation written as a string that is more than a type")
    for node in ast.walk(tree):
        # A `:=` binds in the scope around a comprehension, which Python 3.14's scope table
        # shows as no assignment at all: one that names Python's own is refused wherever it is.
        if isinstance(node, ast.NamedExpr) and isinstance(node.target, ast.Name) and node.target.id in PYTHONS_OWN:
            found.add(f"a name of Python's own (`{node.target.id}`) redefined for the whole file")
        if isinstance(node, ast.ImportFrom) and (node.module or "") in ALLOWED_NAMES:
            if any(a.name not in ALLOWED_NAMES[node.module] for a in node.names):
                found.add("an import")
        if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id in ALLOWED_NAMES:
            if node.attr not in ALLOWED_NAMES[node.value.id]:
                found.add("what reaches past the program")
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
            # A constructor may be written, never called again by name: a stand-in set up a
            # second time pointed at a fresh log (review of 21 December 2026).
            if node.attr in ("__init__", "__post_init__"):
                found.add("what reaches into objects' insides or changes how they compare")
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
    names = set()
    for node in module_scope(tree):
        names.update(bound(node))
    try:
        names |= module_bindings(source)
    except SyntaxError:
        pass
    for name in sorted(names & PYTHONS_OWN):
        found.add(f"a name of Python's own (`{name}`) redefined for the whole file")
    return sorted(found)


if __name__ == "__main__":
    print(json.dumps(reasons(sys.stdin.read())))
