// Queries made at random for `scripts/test-sql.mjs`: whole ones, mostly right, from the
// tables' own columns; and known ones with a word or two dropped, doubled or swapped.

/** Numbers that are the same for the same seed (mulberry32). */
export function random(seed) {
  let a = seed >>> 0;
  const next = () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const below = (n) => Math.floor(next() * n);
  return { chance: (p) => next() < p, below, pick: (list) => list[below(list.length)] };
}

/** Whole statements over `tables`: `{ name: [[column, type], ...] }`. */
export function statements(r, tables) {
  const names = Object.keys(tables);
  let alias = 0;

  const column = (type, scope) => {
    const all = scope.flatMap((s) => s.columns.filter((c) => c[1] === type).map((c) => [s.name, c[0]]));
    if (!all.length) return null;
    const [table, name] = r.pick(all);
    const alone = scope.filter((s) => s.columns.some((c) => c[0] === name)).length === 1;
    return alone && r.chance(0.5) ? name : `${table}.${name}`;
  };
  const literal = (type) =>
    type === "integer" ? String(r.pick([0, 1, 2, 3, 10, -1]))
    : type === "real" ? r.pick(["0.5", "2.0", "1e1", "0.0"])
    : r.pick(["'a'", "''", "'it''s'", "'10'", "'x y'"]);

  function expr(type, scope, depth) {
    const e = (t, d = depth - 1) => expr(t, scope, d);
    if (depth <= 0 || r.chance(0.25)) {
      if (r.chance(0.12)) return "{}";
      return (r.chance(0.75) && column(type, scope)) || literal(type);
    }
    const any = r.pick(["integer", "real", "text"]);
    const shared = [
      () => `coalesce(${e(type)}, ${e(type)})`,
      () => `ifnull(${e(type)}, ${e(type)})`,
      () => `nullif(${e(type)}, ${e(type)})`,
      () => `iif(${e("integer")}, ${e(type)}, ${e(type)})`,
      () => `case when ${test(scope, depth - 1)} then ${e(type)}${r.chance(0.6) ? ` else ${e(type)}` : ""} end`,
      () => `case ${e(any)} when ${e(any)} then ${e(type)} when ${e(any)} then ${e(type)} else ${e(type)} end`,
      () => `cast(${e(any)} as ${type})`,
      () => `${r.pick(["min", "max"])}(${e(type)}, ${e(type)})`,
      () => `(${e(type)})`,
      () => `(${select([type], scope, depth - 2, { one: true })})`,
    ];
    const own = {
      integer: [
        () => `${e("integer")} ${r.pick(["+", "-", "*", "/", "%"])} ${e("integer", 0)}`,
        () => `${e("integer", 0)} ${r.pick(["&", "|"])} ${e("integer", 0)}`,
        () => `-${e("integer", 0).replace(/^-/, "- -")}`,
        () => `~${e("integer", 0)}`,
        () => `abs(${e("integer")})`,
        () => `length(${e("text")})`,
        () => `instr(${e("text")}, ${e("text")})`,
        () => test(scope, depth - 1),
        () => `(${test(scope, depth - 1)})`,
      ],
      real: [
        () => `${e("real")} ${r.pick(["+", "-", "*", "/", "%"])} ${e(r.pick(["real", "integer"]), 0)}`,
        () => `round(${e(r.pick(["real", "integer"]))}${r.chance(0.5) ? `, ${e("integer", 0)}` : ""})`,
        () => `abs(${e("real")})`,
        () => `julianday(${e("integer")}, 'unixepoch')`,
      ],
      text: [
        () => `${e("text")} || ${e(any, 0)}`,
        () => `${r.pick(["lower", "upper", "trim", "ltrim", "rtrim"])}(${e("text")})`,
        () => `substr(${e("text")}, ${e("integer", 0)}${r.chance(0.5) ? `, ${e("integer", 0)}` : ""})`,
        () => `replace(${e("text")}, ${e("text", 0)}, ${e("text", 0)})`,
        () => `date(${e("integer")}, 'unixepoch')`,
        () => `strftime('%Y', ${e("integer")}, 'unixepoch', '+1 month')`,
      ],
    };
    return r.pick(r.chance(0.6) ? own[type] : shared)();
  }

  function test(scope, depth) {
    const type = r.pick(["integer", "real", "text"]);
    const e = (d = depth - 1) => expr(type, scope, d);
    const t = () => test(scope, depth - 1);
    if (depth <= 0) return `${e(0)} ${r.pick(["=", "<>", "<", "is", "is not", ">="])} ${e(0)}`;
    return r.pick([
      () => `${e()} ${r.pick(["=", "<>", "!=", "==", "<", "<=", ">", ">="])} ${e()}`,
      () => `${e()} is ${r.pick(["", "not "])}${r.chance(0.6) ? "null" : e()}`,
      () => `${t()} ${r.pick(["and", "or"])} ${t()}`,
      () => `not ${t()}`,
      () => `(${t()})`,
      () => `${e()} ${r.pick(["", "not "])}between ${e(0)} and ${e(0)}`,
      () => `${e()} ${r.pick(["", "not "])}in (${e(0)}, ${e(0)})`,
      () => `${e()} ${r.pick(["", "not "])}in {}`,
      () => `${e()} ${r.pick(["", "not "])}in (${select([type], scope, depth - 1)})`,
      () => `exists (${select([type], scope, depth - 1)})`,
      () => `${expr("text", scope, depth - 1)} ${r.pick(["like", "glob", "not like"])} ${expr("text", scope, 0)}`,
    ])();
  }

  function source(depth, outer) {
    const name = `t${++alias}`;
    if (depth > 0 && r.chance(0.2)) {
      const types = [r.pick(["integer", "text"]), r.pick(["integer", "real"])];
      const inner = select(types, outer, depth - 1, { names: ["p", "q"] });
      return [`(${inner}) as ${name}`, { name, columns: [["p", types[0]], ["q", types[1]]] }];
    }
    const table = r.pick(names);
    return [`${table} ${r.chance(0.5) ? "as " : ""}${name}`, { name, columns: tables[table] }];
  }

  /** A `select` of one column for each of `types`. */
  function select(types, outer, depth, { names: called, one } = {}) {
    let [from, first] = source(depth, outer);
    const own = [first];
    while (own.length < 3 && r.chance(0.3)) {
      const [text, next] = source(depth - 1, outer);
      own.push(next);
      const join = r.pick(["join", "left join", "cross join", "left join"]);
      from += ` ${join} ${text}`;
      if (join !== "cross join") from += ` on ${test([...own], 1)}`;
    }
    const scope = [...own, ...(r.chance(0.5) ? outer : [])];
    const where = r.chance(0.5) ? ` where ${test(scope, Math.min(depth, 2))}` : "";
    const as = (i) => (called ? ` as ${called[i]}` : "");
    const mode = r.below(4);
    let sql;
    if (mode === 0 && called && r.chance(0.5)) {
      // Grouped by what the first column is, by its name, its number or its own words.
      const key = expr(types[0], own, 1);
      const rest = types.slice(1).map((t, i) => (r.chance(0.3) ? expr(t, own, 0) : aggregate(t, own)) + as(i + 1));
      const by = r.pick([called[0], "1", key]);
      const having = r.chance(0.3) ? ` having ${called[types.length - 1]} is not null` : "";
      const order = r.pick(["", ` order by ${called[0]}`, ` order by ${aggregate("integer", own).replaceAll("{}", "2")}, 1 desc`]);
      sql = `select ${[key + as(0), ...rest].join(", ")} from ${from}${where} group by ${by}${having}${order}`;
    } else if (mode === 0) {
      // Grouped: keys, and aggregates of what isn't one.
      const key = expr(r.pick(["integer", "text"]), own, 1);
      const agg = types.map((t, i) => aggregate(t, own) + as(i));
      const having = r.chance(0.3) ? ` having ${aggregate("integer", own)} > 1` : "";
      sql = `select ${agg.join(", ")} from ${from}${where} group by ${key}${having}`;
    } else if (mode === 1) {
      sql = `select ${types.map((t, i) => aggregate(t, own) + as(i)).join(", ")} from ${from}${where}`;
    } else {
      const items = types.map((t, i) => expr(t, scope, depth) + as(i));
      sql = `select ${r.chance(0.2) ? "distinct " : ""}${items.join(", ")} from ${from}${where}`;
      if (depth > 0 && r.chance(0.12)) {
        const other = select(types, outer, depth - 1).replace(/ (order by|limit) .*$/, "");
        if ((other.match(/\(/g) ?? []).length === (other.match(/\)/g) ?? []).length) {
          sql += ` ${r.pick(["union", "union all", "except", "intersect"])} ${other}`;
        }
      } else if (r.chance(0.3)) {
        sql += ` order by ${expr("integer", own, 1).replaceAll("{}", "1 + 0")}${r.pick(["", " desc"])}`;
      }
    }
    if (one || r.chance(0.2)) sql += ` limit ${r.pick(["1", "{}", "3"])}`;
    return sql;
  }

  function aggregate(type, scope) {
    const e = (t) => expr(t, scope, 1);
    const filter = r.chance(0.15) ? ` filter (where ${test(scope, 1)})` : "";
    const text = type === "text" ? r.pick(["min", "max", "group_concat"]) + `(${e("text")})`
      : type === "real" ? r.pick(["avg", "total", "sum", "min", "max"]) + `(${e("real")})`
      : r.pick([() => "count(*)", () => `count(${e("text")})`, () => `count(distinct ${e("integer")})`,
        () => `sum(${e("integer")})`, () => `max(${e("integer")})`])();
    return text + filter;
  }

  function change() {
    const table = r.pick(names);
    const columns = tables[table];
    const scope = [{ name: table, columns }];
    const some = columns.filter((c, i) => i > 0 && r.chance(0.6));
    const returning = r.chance(0.4) ? ` returning ${expr(r.pick(["integer", "text", "real"]), scope, 1)} as r` : "";
    const what = r.below(4);
    if (what === 0) return `delete from ${table} where ${test(scope, 2)}${returning}`;
    if (what === 1 || !some.length) {
      const set = (some.length ? some : [columns.at(-1)]).map(([n, t]) => `${n} = ${expr(t, scope, 2)}`);
      return `update ${table} set ${set.join(", ")} where ${test(scope, 1)}${returning}`;
    }
    const into = `insert into ${table} (${columns.map((c) => c[0]).join(", ")})`;
    if (what === 2) {
      const row = () => `(${columns.map((c) => expr(c[1], [], 1)).join(", ")})`;
      const both = [{ name: "excluded", columns }, scope[0]];
      const set = () => `do update set ${columns[1][0]} = ${expr(columns[1][1], both, 2)}${r.chance(0.4) ? ` where ${test(both, 1)}` : ""}`;
      const conflict = r.chance(0.5) ? ` on conflict${r.chance(0.7) ? ` (${columns[0][0]})` : ""} ${r.chance(0.3) ? "do nothing" : set()}` : "";
      return `${into} values ${row()}${r.chance(0.3) ? `, ${row()}` : ""}${conflict}${returning}`;
    }
    return `${into} ${select(columns.map((c) => c[1]), [], 1)}${returning}`;
  }

  return () => {
    alias = 0;
    if (r.chance(0.25)) return change();
    if (r.chance(0.15)) {
      // Two `with`s, the second reading the first, and a query that reads both.
      const kinds = [r.pick(["integer", "text"]), r.pick(["integer", "real", "text"])];
      const one = select(kinds, [], 1, { names: ["m", "n"] });
      const w1 = { name: "w1", columns: [["m", kinds[0]], ["n", kinds[1]]] };
      const two = `select ${expr("integer", [w1], 2)}, ${expr("text", [w1], 1)} from w1 where ${test([w1], 1)}`;
      const w2 = { name: "w2", columns: [["u", "integer"], ["v", "text"]] };
      const out = r.pick(["integer", "real", "text"]);
      const from = r.pick(["w1, w2", "w1 left join w2 on w2.u > 1", "w2 left join w1 on true"]);
      return `with w1 as (${one}), w2 (u, v) as (${two}) select ${expr(out, [w1, w2], 2)} as c from ${from} where ${test([w1, w2], 2)}`;
    }
    const types = Array.from({ length: 1 + r.below(3) }, () => r.pick(["integer", "real", "text"]));
    return select(types, [], 1 + r.below(3), { names: ["c1", "c2", "c3"] });
  };
}

/** `sql` with a few of its words changed; `words` are all that could take their place. */
export function mutate(r, sql, words) {
  const own = sql.match(/'(?:[^']|'')*'|"[^"]*"|\{\w*\}|\w+(?:\.\d+)?|[<>=!|]{2}|\S/g) ?? [];
  for (let n = 1 + r.below(2); n > 0 && own.length; n--) {
    const i = r.below(own.length);
    const j = r.below(own.length);
    switch (r.below(6)) {
      case 0: own.splice(i, 1); break;
      case 1: own.splice(i, 0, own[i]); break;
      case 2: [own[i], own[j]] = [own[j], own[i]]; break;
      case 3: own[i] = r.pick(words); break;
      case 4: own.splice(i, 0, r.pick(words)); break;
      default: own[i] = own[j];
    }
  }
  return own.join(" ").replace(/ ?\. ?/g, ".").replace(/(\w) \(/g, "$1(");
}
