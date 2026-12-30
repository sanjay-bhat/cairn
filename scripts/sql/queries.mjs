// The queries `scripts/test-sql.mjs` compares on, against `shop` of schemas.mjs. `{}` is a
// value from the program.

// Both take these: names, types, nulls, tables and kinds are compared on real rows.
export const good = `
select 1 as one
select 1 as one, 'x' as two, 2.5 as three, true as four;
select id from users
select ID, Email from USERS
select * from users
select * from orders
select users.* from users
select u.*, 1 as one from users u
select u.id, o.id as order_id from users as u join orders as o on o.user_id = u.id
select u.id, o.id as order_id from users u left join orders o on o.user_id = u.id
select u.id, o.cents from users u left outer join orders o on o.user_id = u.id and o.cents > {}
select u.id, o.cents, i.sku from users u left join orders o on o.user_id = u.id left join items i on i.order_id = o.id
select u.id, o.cents, i.sku from users u left join orders o on o.user_id = u.id inner join items i on i.order_id = o.id
select u.id, t.name from users u cross join tags t
select u.id, t.name from users u, tags t where t.uses > u.age
select a.name, b.name as parent from tags a left join tags b on b.name = a.parent
select id, name as label from users order by label
select id, name as label from users order by lower(label), 1 desc
select id from users order by age desc nulls last, name collate nocase asc nulls first
select id from users order by 1
select id, name from users order by 2, 1 desc
select name as id, age from users order by id
select id from users where id = {}
select id from users where {} = id
select id from users where email = {} and active = true
select id from users where not active
select id from users where not (age > 3 or name is null)
select id from users where age is null
select id from users where age is not null
select id from users where name is {}
select id from users where name is not {}
select id from users where age <> {}
select id from users where age != {}
select id from users where score == {}
select id from users where score > {} and score <= 5
select id from users where age between {} and {}
select id from users where age not between 1 and 10 and name = {}
select id from users where id in (1, 2, 3)
select id from users where id in ({}, {})
select id from users where id not in (1, {})
select id from users where name in ('a', 'b', {})
select id from users where {} in (id, age)
select id from users where id in (select user_id from orders)
select id from users where id not in (select user_id from orders where status = {})
select id from users where {} in (select user_id from orders)
select id from users where name like {}
select id from users where name not like 'a%'
select id from users where name like '10\\%' escape '\\'
select id from users where name glob '*a*'
select id from users where name not glob {}
select id from users where exists (select 1 from orders where orders.user_id = users.id)
select id from users where not exists (select 1 from orders o where o.user_id = users.id and o.cents > {})
select id from users u where (select count(*) from orders o where o.user_id = u.id) > {}
select id from users limit 10
select id from users limit {}
select id from users limit {} offset {}
select id from users limit 10 offset ({} - 1) * 10
select id from users order by id limit {} + 1
select id from users order by id limit {} - 2 offset {}
select id from users limit -1 offset 1
select id from users where id in (select user_id from orders where cents > {} limit {}) and age < {}
select distinct name from users
select distinct status, user_id from orders order by status
select count(*) as n from users
select count(*) from users
select count(id), count(name), count(distinct name) from users
select count(*) as n from users where id = {}
select sum(cents) as total from orders
select sum(age) as a, total(age) as b, avg(age) as c, min(age) as d, max(age) as e from users
select sum(score) as a, total(score) as b, avg(score) as c, min(score) as d, max(score) as e from users
select min(name) as a, max(email) as b, group_concat(name) as c, group_concat(email, '; ') as d from users
select coalesce(sum(cents), 0) as total from orders
select coalesce(avg(cents), 0) as mean from orders
select coalesce(avg(cents), {}) as mean from orders
select total(cents) / count(*) as mean from orders
select user_id, count(*) as n from orders group by user_id
select user_id, count(*) as n, sum(cents) as total from orders group by user_id having count(*) > {}
select user_id, sum(cents) as total from orders group by user_id having total > {} order by total desc
select user_id, sum(cents) as total from orders group by user_id having sum(cents) > 10 order by sum(cents), user_id
select status, max(note) as note, min(cents) as least from orders group by status order by 2
select status, sum(weight) as w, avg(weight) as m from orders group by 1
select lower(name) as low, count(*) as n from users group by low
select lower(name) as low, count(*) as n from users group by lower(name)
select lower(name) as low, count(*) as n from users group by 1 order by n desc
select lower(name) || '!' as low, count(*) as n from users group by lower(name)
select LOWER( name ) as low, count(*) as n from users group by lower(name)
select date(created, 'unixepoch') as day, count(*) as n from users group by day order by day
select strftime('%Y-%m', created, 'unixepoch') as month, count(*) as n from users group by month
select u.id, u.name, count(o.id) as n from users u left join orders o on o.user_id = u.id group by u.id
select u.id, u.name, u.score, sum(o.cents) as s from users u left join orders o on o.user_id = u.id group by u.id
select u.*, count(o.id) as n from users u left join orders o on o.user_id = u.id group by u.id
select i.order_id, i.line, i.sku, count(*) as n from items i group by i.order_id, i.line
select active, count(*) filter (where age > 10) as old, sum(age) filter (where name is not null) as s from users group by active
select active, max(age) as m from users group by active having max(age) is not null
select age / 10 as decade, count(*) as n from users group by age / 10
select case when age > 10 then 'old' else 'young' end as kind, count(*) as n from users group by kind
select age + 1 as a, age - 1 as b, age * 2 as c, age / 2 as d, age % 2 as e, -age as f, +age as g from users
select age / score as a, score / 2 as b, score / 0.5 as c, id / 2 as d, id / age as e, id % age as f from users
select score % 3 as a, id % 3 as b from users
select age / 0 as never, 7 / 2 as three, 7 / 2.0 as real, 7 % 0 as none from users
select score * 1.2 as a, id * 1.5 as b, score + id as c from users
select id & 1 as a, id | 2 as b, id << 2 as c, id >> 1 as d, ~id as e, ~age as f from users
select name || ' <' || email || '>' as a, email || id as b, email || score as c from users
select 1 + 2 * 3 as a, (1 + 2) * 3 as b, 1 || 2 || 3 as c, 2 - 1 - 1 as d from users
select 1 < 2 as a, 1 = 1 = 1 as b, not 1 = 2 as c, 1 or 0 and 0 as d, 3 > 2 > 1 as e
select age > 3 as a, name = 'a' as b, age is null as c, age > 3 and name = 'a' as d, not age as e from users
select id = 1 as a, id in (1, 2) as b, id between 1 and 2 as c, email like 'a%' as d, name like 'a%' as e from users
select age in (1, 2) as a, id in (1, null) as b, id in (select age from users) as c, id in (select id from orders) as d from users
select id is 1 as a, age is not null as b, age is 3 as c, name is not 'x' as d from users
select abs(age) as a, abs(id) as b, abs(score) as c, round(score) as d, round(score, 1) as e, round(id) as f, round(age) as g from users
select length(name) as a, length(email) as b, upper(name) as c, lower(email) as d from users
select trim(name) as a, trim(email, 'a') as b, ltrim(email) as c, rtrim(name, 'x') as d from users
select substr(email, 1, 3) as a, substr(name, 2) as b, substring(email, -2) as c, substr(email, {}, {}) as d from users
select instr(email, '@') as a, instr(name, {}) as b, replace(email, 'a', 'b') as c, replace(name, {}, {}) as d from users
select coalesce(name, email) as a, coalesce(name, age || '') as b, coalesce(name, 'none') as c, ifnull(age, 0) as d from users
select coalesce(name, {}) as a, ifnull({}, email) as b, coalesce({}, name, email) as c, coalesce(null, email) as d from users
select nullif(email, '') as a, nullif(id, 0) as b, nullif(score, 1) as c from users
select iif(age > 10, 'old', 'young') as a, iif(active, name, email) as b, iif(active, 1, 2.5) as c from users
select max(id, age) as a, min(id, 3) as b, max(score, id) as c, min(email, 'm') as d, max(id, {}) as e from users
select case when age > 10 then 'old' end as a, case when age > 10 then 1 else 0 end as b from users
select case active when 1 then 'yes' when 0 then 'no' else 'maybe' end as a, case age when {} then name else email end as b from users
select case when active then {} else 1 end as a, case when active then name else {} end as b from users
select cast(age as text) as a, cast(score as integer) as b, cast(email as integer) as c, cast(id as real) as d, cast(name as real) as e from users
select cast({} as text) as a, cast({} as integer) as b, cast({} as real) as c
select cast(null as integer) as a, cast(null as text) as b
select id from users where cast({} as text) is null or name is {}
select id from users where cast({} as integer) is null or age = 3
select date(created, 'unixepoch') as a, time(created, 'unixepoch') as b, datetime(created, 'unixepoch', '+1 day') as c from users
select julianday(created, 'unixepoch') as a, unixepoch(created, 'unixepoch', 'start of month') as b from users
select datetime({} / 1000, 'unixepoch') as a, date(score) as b from users
select (select count(*) from orders) as a, (select max(cents) from orders) as b, (select name from tags where uses > 3) as c
select (select 1) as a, (select 1 where false) as b, (select count(*) from orders limit 1) as c, (select count(*) from orders having count(*) > 100) as d
select u.id, (select count(*) from orders o where o.user_id = u.id) as n, (select max(o.cents) from orders o where o.user_id = u.id) as m from users u
select u.id, (select o.id from orders o where o.user_id = u.id order by o.id desc limit 1) as newest from users u
select id from users where age = (select max(age) from users)
select id from users where age > (select avg(age) from users) and id > 1
select s.n from (select count(*) as n from users) as s
select s.name, s.n from (select u.name, count(*) as n from users u join orders o on o.user_id = u.id group by u.id, u.name) s where s.n > {}
select n from (select count(*) as n from users)
select a.id, b.m from users a left join (select user_id, max(cents) as m from orders group by user_id) b on b.user_id = a.id
select * from (select id, name from users) t
select * from (select ID, "Name" from users) t
select t.*, u.NAME from (select u.Email, U.Id from users u) t join users u on u.id = t.id
select * from (select * from (select EMAIL from (select Email from users) a) b) c
with t as (select Email from users union select name from users) select email as e, t.* from t
select t.id as x from (select id from users where age > {} order by id limit 5) t where t.id < {}
with t as (select id, age from users) select id from t where age > 3
with t (a, b) as (select id, name from users) select a, b from t
with a as (select id from users), b as (select id from a where id > {}) select id from b
with big as (select user_id, sum(cents) as total from orders group by user_id) select u.name, big.total from users u left join big on big.user_id = u.id
with t as (select id from users) select id from users where id in (select id from t)
select id from users where id in (with t as (select user_id from orders) select user_id from t)
with t as (select 1 as x) select a.x, b.x as y from t a cross join t b
select id from users union select user_id from orders
select id from users union all select id from orders
select id, name from users union all select id, note from orders order by id desc limit {}
select id as k from users union select order_id from items order by k
select id from users intersect select user_id from orders
select id from users except select user_id from orders order by 1
select 'user' as kind, id from users union all select 'order', id from orders order by kind, id
select age from users union select score from users
select null as x union all select 1
select id, null as note from users union all select id, note from orders
select id from users where id in (select user_id from orders union select age from users)
select x from (select id as x from users union all select cents from orders) where x > {}
select id from users where id in {list}
select id from users where id not in {list} and name in {list}
select id from users where score in {list}
select id from users where lower(name) in {list} order by id limit {}
select count(*) as n from orders where status in {list} group by user_id
select id from users where (id > 1 and (age < 3 or age > 10)) or name = 'a'
select id from users where id + 1 = {} and {} < id * 2
select id from users where -{} = id
select id from users where {} + 1 > age
select id from users where length({}) > length(name)
select id from users where instr(lower(name), lower({})) > 0
select id from users where email = 'it''s'
select id from users where email = 'a -- b' /* a comment */ and id > 0 -- the end
select "order", "group", key, "end", scheme from odd
select odd."order" as x from odd where "group" = 'a' and "end" > 1 order by "order"
select "id" from "users" where "users"."email" = {}
select "id" as "ID2", name "n" from users
select id x, name y from users z
select t.uses, t.colour from tags t where t.parent is null
select i.sku from items i where i.price * i.count > {} and i.sku = {}
select sku from items where sku = 'A' collate binary
select sku collate nocase as s from items order by s
select id,name from users where id=1 and(name='a')or(not(active))
select id from users where 1
select id from users where true and id
select -1 as a, - -1 as b, +2.5 as c, -id as d, -(-id) as e, -score as f from users
select 9223372036854775807 as big, 1e10 as r, .5 as h, 2.50 as t, 1E+2 as e
select 'a' as "select"
select id as value, name as key, email as type from users
select max(id) as m from users where false
select count(*) as n, 'x' as k from users
select 'x' as k, 1 as one from users group by age
select count(*) + 1 as n, count(*) * 2.5 as r, -count(*) as neg, count(*) > 3 as many from users
select sum(iif(active, 1, 0)) as n, sum(active) as m, sum(age > 3) as k, avg(age * 2) as a from users
select count(case when active then 1 end) as n, max(case when active then name end) as m from users
select group_concat(distinct name) as g from users
select group_concat(id) as g, group_concat(score, '-') as h from users group by active
select min(age, 5) as a from users group by age
select (age + 1) * 2 as a from users group by age + 1
select user_id from orders group by user_id having min(cents) > 0 and count(distinct status) >= 1
select count(*) as n from (select distinct user_id from orders)
select o.id from orders o where o.user_id = (select u.id from users u where u.email = {} limit 1)
select o.id from orders o join users u on u.id = o.user_id join items i on i.order_id = o.id where u.name = {} and i.count > {}
select u.id from users u where exists (select 1 from orders o where o.user_id = u.id and exists (select 1 from items i where i.order_id = o.id and i.price > u.score))
select u.id from users u where exists (select 1 from (select user_id from orders where user_id = u.id) x)
select u.id, (select sum(o.cents + u.id) from orders o) as s from users u
select case when exists (select 1 from users) then 1 else 0 end as any_users
select id from users order by case when active then 0 else 1 end, id
select id from users order by age + id, length(name)
select id, count(*) as n from users group by id order by name
select id from users order by (select count(*) from orders o where o.user_id = users.id)
select user_id from orders group by user_id order by max(id) desc limit 3
select name from users where age is not null and name is not null order by name limit 1 offset 2
select round(avg(score), 2) as r, round(total(cents) / 100.0, 2) as t from users, orders
select id from users where age = {} or (age is null and {} > 3)
insert into users (email, created) values ({}, {})
insert into users (email, name, created) values ({}, {}, {}) returning id
insert into users (email, name, age, created) values ({}, {}, {}, 5), ({}, null, 3, {}) returning id, name, age, score
insert into users (id, email, created) values ({}, {}, 1) returning *
insert into users values ({}, {}, {}, {}, {}, {}, {})
insert into users (email, created) select name, uses from tags where uses > {}
insert into users (email, created) select {} , {}
insert into users (email, created) values (lower({}), {} + 1) returning email, email || '!' as loud, created + 1 as c
insert into users (email, created) values ({}, 1) on conflict (email) do nothing
insert into users (email, created) values ({}, 1) on conflict do nothing returning id
insert into users (email, created) values ({}, 1) on conflict (email) do update set name = {}, created = excluded.created
insert into users (email, name, created) values ({}, {}, 1) on conflict (email) do update set name = coalesce(excluded.name, name) where users.name is null returning id, name
insert into users as u (email, created) values ({}, 1) on conflict (email) do update set score = u.score + 1, age = excluded.age
insert into users (id, email, created) values (1, {}, 1) on conflict (id) do update set email = excluded.email
insert into items (order_id, line, sku) values ({}, {}, {}) on conflict (order_id, line) do update set count = count + excluded.count
insert into items (order_id, line, sku) values (1, 1, 'x') on conflict (line, order_id) do nothing
insert into items (order_id, line, sku) values (1, 1, 'x') on conflict (order_id, sku) do nothing
insert into tags (name, uses) values ({}, 1) on conflict (name) do update set uses = uses + 1 returning uses
insert into tags (name) select name from users where name is not null on conflict (name) do update set uses = tags.uses + 1
insert into tags (name) select name from users where true union select email from users where true on conflict do nothing
insert into tags (name) values ({}) on conflict do update set uses = 0
insert into odd default values
insert into odd default values returning "order", "group"
insert into odd ("order", key, "end") values (1, {}, {})
with t as (select id from users where id < {}) insert into orders (user_id, cents) select id, 5 from t
insert into orders (user_id, cents, weight) values ((select id from users where email = {}), 3, 2)
insert into orders (user_id, cents) with t as (select id from users) select id, 1 from t
update users set name = {} where id = {}
update users set name = {}, age = age + 1, score = {} where id = {} returning id, age, name
update users set name = coalesce({}, name), age = coalesce({}, age) where id = {}
update users as u set age = u.age + 1 where u.id = {}
update users set score = 1 where true
update users set score = age where age is not null
update users set active = not active where id in {list}
update users set age = (select count(*) from orders where orders.user_id = users.id) where id > 0
update users set name = null, age = null where email like {}
update orders set status = 'paid' where id in (select id from orders where cents > {} limit 2)
update orders set status = case when cents > 3 then 'paid' else 'new' end where user_id = {} returning *
update orders set weight = cents / 100.0 where weight is null
update items set price = null, count = count - {} where order_id = {} and count >= {}
update tags set parent = {} where name = {}
with t as (select id from users) update orders set cents = 1 where user_id in (select id from t)
update odd set "group" = 'x', scheme = {} where "order" = 1 returning "group" as g, scheme
delete from users where id = {}
delete from users where true
delete from users where id in {list} returning id, email
delete from orders where user_id not in (select id from users)
delete from orders as o where o.cents < {} returning cents
delete from items where order_id = {} and line = {}
delete from tags where name = {} returning *
with old as (select id from users where created < {}) delete from users where id in (select id from old)
DELETE FROM users WHERE NOT EXISTS (SELECT 1 FROM orders WHERE orders.user_id = users.id)
delete from users where id = 1;
`.trim().split("\n").map((q) => q.trim());

// Neither takes these.
export const bad = `
select
select from users
selec id from users
select id from
select id from user
select nmae from users
select u.nmae from users u
select users.id from users u
select o.id from users u
select id from users where nmae = 1
select id from users where name = "paid"
select id from users u join orders o on o.user_id = u.id
select id from users order by missing
select id from users group by missing
select id from users order by 2
select id from users order by 0
select id from users order by -1
select id from users group by 2
select id from users group by 0
select id, from users
select id users where
select id from users where
select id from users where id =
select id from users where id = = 1
select id from users where (id = 1
select id from users where id = 1)
select id from users where id in
select id from users where id between 1
select id from users where name like
select id from users where count(*) > 1
select id from users where sum(age) > 1
select id from users group by count(*)
select sum(sum(age)) from users
select count(max(id)) from users
select id from users having id > 1
select id from users limit
select id from users offset 3
select id from users limit id
select id from users where id = 1 limit 1 where 2
select id from users where id in (select id, name from users)
select (select id, name from users) as x
select id from users union select id, name from users
select id from users order by id union select id from orders
select id from users union select id from orders order by name
select id from users limit 1 union select id from orders
select * 
select *, 1
select missing.* from users
select missing(id) from users
select missing() from users
select count(id, name) from users
select sum() from users
select sum(id, 2) from users
select avg(*) from users
select lower() from users
select lower(name, email) from users
select substr(name) from users
select substr(name, 1, 2, 3) from users
select replace(name, 'a') from users
select round(1, 2, 3)
select coalesce(name) from users
select ifnull(name) from users
select ifnull(name, 'a', 'b') from users
select nullif(name) from users
select instr(name) from users
select abs() from users
select date(created, 'unixepoch' from users
select case end from users
select case when active then 1
select case when active else 2 end from users
select cast(id) from users
select id from users u, orders o where id = 1
select id from users join on 1
select id from users left orders
select id from (select id from users
select nope from (select id from users)
select s.name from (select id from users) s
with t as (select id from users) select name from t
with t as (select id from t2) select id from t
with t (a, b) as (select id from users) select a from t
with t as (select 1 as x), t as (select 2 as x) select x from t
with select 1
with t as select 1 select x from t
with users as (select * from users) select id from users
select 'abc
select "abc
select id from users where id = 1 /
select 1 2
select 1 as
select a.b.c.d from users
insert into users
insert into users (email)
insert into users (missing) values (1)
insert into missing (a) values (1)
insert into users (email, created) values (1)
insert into users (email, created) values ('a', 1, 2)
insert into users (email, created) values ('a', 1), ('b')
insert into users values (1, 'a')
insert into users (email, created) select 1
insert into users (email, created) values (name, 1)
insert into users (email, created) values ('a', count(*))
insert into users (email, created) values ('a', 1) on conflict (name) do nothing
insert into users (email, created) values ('a', 1) on conflict (missing) do nothing
insert into users (email, created) values ('a', 1) on conflict (email, name) do nothing
insert into orders (user_id, cents) values (1, 1) on conflict (user_id) do nothing
insert into users (email, created) values ('a', 1) on conflict (email) do
insert into users (email, created) values ('a', 1) on conflict (email) do update
insert into users (email, created) values ('a', 1) on conflict (email) do update set missing = 1
insert into users (email, created) values ('a', 1) on conflict (email) do update set name = excluded.missing
insert into users (email, created) values ('a', 1) returning missing
insert into users (email, created) values ('a', 1) returning excluded.id
insert into users (email, created) values ('a', 1) returning count(*)
insert into users (email, created) values ('a', 1) returning users.*
insert into tags (name) select name from users on conflict (name) do nothing
insert users (email) values ('a')
update users
update users set
update users set missing = 1 where id = 1
update missing set a = 1 where a = 1
update users set name = missing where id = 1
update users set name = 'x' where missing = 1
update users set age = count(*) where id = 1
update users set users.name = 'x' where id = 1
update users set name 'x' where id = 1
update users set name = 'x' where id = 1 returning missing
update users u set name = 'x' where u.id = 1
delete users where id = 1
delete from missing where id = 1
delete from users where missing = 1
delete from users where id = 1 order
delete * from users where id = 1
drop users
hello
`.trim().split("\n");

// SQLite takes these, and Cairn refuses them on purpose, with words from its message.
export const strict = [
  ["", "expected"],
  // Node runs the first statement and says nothing of the rest.
  ["select 1 as x; select 2", "one statement"],
  ["select id from users; drop table users", "one statement"],
  ["select id from users where id = 1; delete from users where true", "one statement"],
  ["insert into users (email, created) values ('a', 1); --\n delete from users where true", "one statement"],
  ["select id from users;;", "one statement"],
  ["pragma table_info(users)", "expected `select`"],
  ["explain select 1 as x", "expected `select`"],
  ["vacuum", "expected `select`"],
  ["begin", "expected `select`"],
  ["drop table tags", "expected `select`"],
  ["create table x (a integer) strict", "expected `select`"],
  ["alter table tags add column z text", "expected `select`"],
  ["attach ':memory:' as other", "expected `select`"],
  ["values (1)", "expected `select`"],
  ["replace into tags (name) values ('a')", "replace into"],
  ["insert or replace into tags (name) values ('a')", "or replace"],
  ["insert or ignore into tags (name) values ('a')", "or replace"],
  ["update or ignore tags set name = 'a' where name = 'b'", "or replace"],
  ["delete from users", "delete every row"],
  ["update users set age = 1", "change every row"],
  ["update users set age = o.cents from orders o where o.user_id = users.id", "update ... from"],
  ["update users set (age, name) = (1, 'x') where id = 1", "several columns"],
  ["update users set age = 1, age = 2 where id = 1", "set twice"],
  ["insert into users (email) values ('a')", "`created` needs a value"],
  ["insert into users (email, email, created) values ('a', 'b', 1)", "given twice"],
  ["insert into users (email, created) values (null, 1)", "can't be null"],
  ["insert into users (email, created) values (1, 1)", "`email` is `text`"],
  ["insert into users (email, created) values ('a', '1')", "`created` is `integer`"],
  ["insert into users (email, created) values ('a', 1.5)", "`created` is `integer`"],
  ["insert into users (email, created) select name, score from users", "`created` is `integer`"],
  ["update users set name = age where id = 1", "`name` is `text`"],
  ["update users set id = null where id = 1", "can't be null"],
  ["insert into users (email, created) values ('a', 1) on conflict (email) where true do nothing", "right after"],
  ["insert into orders (user_id, cents) values (1, 1) on conflict (user_id) where status = 'paid' do nothing", "right after"],
  ["insert into users (email, created) values ('a', 1) on conflict (email) do nothing on conflict (id) do nothing", "second `on conflict`"],
  ["insert into odd (key) values ('a') on conflict do nothing", "no row can be in conflict"],
  ["with recursive t as (select 1 as x) select x from t", "with recursive"],
  ["with t as (select 1 as x union all select x + 1 from t where x < 5) select x from t", "before it is defined"],
  ["with a as (select x from b), b as (select 1 as x) select x from a", "before it is defined"],
  ["with users as (select 1 as id) select id from users", "already a table"],
  ["with t as materialized (select 1 as x) select x from t", "expected `(`"],
  ["with t as (select missing from users) select 1 as x", "no column"],
  ["with t as (select 1) select * from t", "needs a name"],
  // SQLite takes it, reads the last `id` as the outer table's, and deletes every user.
  ["with old as (select 100 from users where created < {}) delete from users where id in (select id from old)", "needs a name"],
  ["select id from users right join orders on orders.user_id = users.id", "right join"],
  ["select 1 as x from users full join orders on orders.user_id = users.id", "full join"],
  ["select 1 as x from users natural join orders", "natural join"],
  ["select 1 as x from users join orders using (id)", "using"],
  ["select 1 as x from users join orders", "expected `on`"],
  ["select 1 as x from users a join orders b on c.line = b.id join items c on true", "joined later"],
  ["select 1 as x from users, users", "two tables here"],
  ["select 1 as x from users u, orders u", "two tables here"],
  ["select users.id, orders.id from users, orders", "two columns are called `id`"],
  ["select * from users, orders", "two columns are called `id`"],
  ["select id, id from users", "two columns are called `id`"],
  ["select id, count(*) as n from users", "one row for the whole table"],
  ["select name, max(age) as m from users group by active", "differ from row to row"],
  ["select * from users group by age", "differ from row to row"],
  ["select id from orders group by user_id order by cents", "differ from row to row"],
  ["select (select u.name) as x, count(*) as n from users u", "one row for the whole table"],
  ["select (select max(u.age) from orders) as x from users u", "only the query around it"],
  ["select count(*) from users where id = null", "never true"],
  ["select id from users where name <> null", "never true"],
  ["select id from users where name = 3", "this is `integer`, beside `text`"],
  ["select id from users where age = 'x'", "this is `text`, beside `integer`"],
  ["select id from users where age in (1, 'x')", "beside `integer`"],
  ["select id from users where age in (select name from users)", "beside `integer`"],
  ["select id from users where age between 'a' and 'b'", "beside `integer`"],
  ["select id from users where name", "a condition"],
  ["select id from users where score", "a condition"],
  ["select id from users where active and name", "a condition"],
  ["select name + 1 as x from users", "arithmetic takes a number"],
  ["select -name as x from users", "takes a number"],
  ["select sum(name) as x from users", "takes a number"],
  ["select ~score as x from users", "whole number"],
  ["select score & 1 as x from users", "whole number"],
  ["select length(id) as x from users", "takes text"],
  ["select lower(age) as x from users", "takes text"],
  ["select id from users where age like '1%'", "compares text"],
  ["select round(name) as x from users", "takes a number"],
  ["select coalesce(name, 1) as x from users", "beside `text`"],
  ["select case when active then 1 else 'x' end as x from users", "beside `integer`"],
  ["select id from users union select email from users", "beside `integer`"],
  ["select null as x", "always null"],
  ["select {} as x", "what type"],
  ["select id from users where {}  is null", "what type"],
  ["select id from users where {} = {}", "what type"],
  ["select id from users where {}", ""],
  ["select sum({}) as x from users", "what type"],
  ["select id from users order by {}", "order by"],
  ["select id from users order by age = {}", "order by"],
  ["select id from users group by {}", "what type"],
  ["select id from users order by 'name'", "does nothing"],
  ["select count(*) as n from users group by 'name'", "does nothing"],
  ["select id from users limit 5, 10", "with a comma"],
  ["select id from users limit '3'", "a limit"],
  ["select id from users limit null", "can't be null"],
  ["select id from users limit {} / {}", "can't be null"],
  ["select id from users where id in ()", "empty"],
  ["select id from users where id in tags", "after `in`"],
  ["select id from users where (id, age) = (1, 2)", "several values"],
  ["select id from users where (id, age) in (select 1, 2)", "several values"],
  ["select id from users where age isnull", "expected"],
  ["select id from users where age notnull", "expected"],
  ["select id from users where age is distinct from 3", "expected"],
  ["select id from users where name regexp 'a'", "expected"],
  ["select id from users where name match 'a'", "expected"],
  ["select id from users where name like 'a' escape {}", "one character"],
  ["select id from users where name like 'a' escape 'ab'", "one character"],
  ["select random() as x", "isn't a function"],
  ["select last_insert_rowid() as x", "isn't a function"],
  ["select changes() as x", "isn't a function"],
  ["select sqlite_version() as x", "isn't a function"],
  ["select typeof(id) as x from users", "isn't a function"],
  ["select hex(name) as x from users", "isn't a function"],
  ["select printf('%d', id) as x from users", "isn't a function"],
  ["select zeroblob(1000000000) as x", "isn't a function"],
  ["select json_extract(name, '$.a') as x from users", "isn't a function"],
  ["select concat(name, 'a') as x from users", "isn't a function"],
  ["select date() as x", "or more values"],
  ["select date('now') as x", "takes a number"],
  ["select date(name) as x from users", "takes a number"],
  ["select date(created, 'localtime') as x from users", "don't depend on the machine"],
  ["select date(created, name) as x from users", "written out in quotes"],
  ["select unixepoch(created, 'subsec') as x from users", "written out in quotes"],
  ["select strftime(name, created) as x from users", "written out in quotes"],
  ["select current_timestamp as x", "clock"],
  ["select count() as x from users", "isn't called like this"],
  ["select row_number() over (order by id) as x from users", "isn't a function|window"],
  ["select sum(age) over () as x from users", "window function"],
  ["select group_concat(name order by id) as x from users", "inside a function"],
  ["select lower(distinct name) as x from users", "group of rows"],
  ["select name -> '$.a' as x from users", "->"],
  ["select x'41' as x", "bytes"],
  ["select 0x10 as x", "isn't a number"],
  ["select 9223372036854775808 as x", "too large"],
  ["select 1e999 as x", "too large"],
  ["select rowid from users", "no column"],
  ["select oid from users", "no column"],
  ["select id from main.users", "database's name"],
  ["select main.users.id from users", "three parts"],
  ["select id from [users]", "no place"],
  ["select id from `users`", "no place"],
  ["select name from sqlite_master", "belong to the tools"],
  ["select name from sqlite_schema", "belong to the tools"],
  ["select value from json_each('[1]')", "in place of a table"],
  ["select name from pragma_table_info('users')", "in place of a table"],
  ["select name from pragma_database_list", "no table"],
  ["select id from users indexed by orders_by_user", "indexed by"],
  ["select id from users not indexed", "indexed by"],
  ["select id 'x' from users", "expected"],
  ["select id key from users", "expected"],
  ["select id as 'x' from users", "expected a name"],
  ["select all id from users", "expected a value"],
  ["select cast(id as) as x from users", "expected a type"],
  ["select users.id from users join orders on uses > 1 join tags on true", "joined later"],
  ["select id from users where age = not active", "expected|no column"],
  ["select lower(name) as low from users where low = 'a'", "isn't known here"],
  ["select id from (users)", "expected `select`"],
  ["select id from users where id = ?", "has no place"],
  ["select id from users where id = :id", "has no place"],
  ["select id from users where id = @id", "has no place"],
  ["select id from users where id = $id", "has no place"],
  ["select id from users where exists (values (1))", "expected `select`"],
  ["select id from users window w as ()", "window"],
];

// A `{}` where SQL would read it as something else, or not at all.
export const holes = [
  ["select id from users where name = '{}'", "quoted text"],
  ["select id from users where name like '%{}%'", "quoted text"],
  ["select id from users where \"{}\" = 1", "quoted text"],
  ["select id from users -- {}", "a comment"],
  ["select id from users /* {} */", "a comment"],
  ["select id from {}", "a table's name"],
  ["select id from users order by {}", "order by"],
  ["select id from users order by id {}", "expected"],
  ["select id as {} from users", "a name"],
  ["insert into {} (a) values (1)", "a table's name"],
  ["insert into users ({}) values (1)", "a column's name"],
  ["update users set {} = 1 where id = 1", "a column's name"],
  ["update users set age = 1 {}", "expected"],
  ["{}", "expected `select`"],
  ["select id from users where {} id = 1", "expected"],
  ["select id from users where id {} 1", "expected"],
  ["select id from users where name like {} escape {}", "one character"],
  ["select strftime({}, created) as x from users", "written out"],
  ["select {}(name) as x from users", "expected"],
  ["select id{} from users", "expected"],
  ["select id from users where id in ({list})", ""],
];
