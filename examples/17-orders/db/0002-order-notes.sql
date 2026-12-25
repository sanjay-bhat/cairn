-- A word from the customer, and a short way to an item's latest orders.
alter table orders add column note text;
create index orders_by_item on orders (item_id, made_at);
