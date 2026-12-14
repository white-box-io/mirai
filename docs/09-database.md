# Database tools

All database work goes through the `mirai_mysql` tools and the connections in Settings → MySQL.

## A project's database

Settings → Projects → pick the project → **Database**: choose the **Connection**, then the **Database** (Mirai lists them from the server). The `mysql_query` and `mysql_schema` tools then accept `folder` instead of a connection and database name.

## What is allowed

- **Live connections:** one `SELECT`, `SHOW`, `DESCRIBE` or `EXPLAIN` per call, at most 200 rows, 20 seconds. Anything that changes data is refused.
- **Local connections:** any SQL.

## Heavy work

`mysql_pull_tables` copies tables from a live connection into local MySQL, so big lookups run locally.
