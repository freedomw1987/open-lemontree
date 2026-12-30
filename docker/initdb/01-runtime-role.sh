#!/bin/sh
# 建立／修正非 superuser／非 owner runtime login role；密碼與角色名只從環境注入。
set -eu
if [ -z "${LT_APP_DB_PASSWORD:-}" ]; then
  echo "RUNTIME_ROLE_PROVISION=SKIP (LT_APP_DB_PASSWORD 未設定；保留預設 owner 模式)"
  exit 0
fi

PSQL=${LT_PROVISION_PSQL:-psql}
if [ -n "${LT_PROVISION_PG_TARGET:-}" ]; then
  PG_HOST=${LT_PROVISION_PG_TARGET%:*}
  PG_PORT=${LT_PROVISION_PG_TARGET##*:}
  : "${PG_HOST:?direct target host required}" "${PG_PORT:?direct target port required}"
  : "${POSTGRES_PASSWORD:?direct mode requires POSTGRES_PASSWORD for owner SCRAM login}"
  export PGPASSWORD="$POSTGRES_PASSWORD"
  PSQL_ARGS="-h $PG_HOST -p $PG_PORT"
  echo "RUNTIME_ROLE_BOOTSTRAP=DIRECT host=$PG_HOST port=$PG_PORT"
else
  PSQL_ARGS=""
fi

# PGOPTIONS 的 -c 才是 PostgreSQL backend 設定；--set 不是合法 backend 選項。
PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD -c lt.runtime_role=${LT_RUNTIME_ROLE:-lt_app}" \
  $PSQL $PSQL_ARGS -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" <<'SQL'
select format('create role %I login nosuperuser nocreatedb nocreaterole noinherit password %L',
  current_setting('lt.runtime_role'), current_setting('lt.runtime_password'))
where not exists (select 1 from pg_roles where rolname = current_setting('lt.runtime_role')) \gexec
select format('alter role %I login nosuperuser nocreatedb nocreaterole noinherit password %L',
  current_setting('lt.runtime_role'), current_setting('lt.runtime_password')) \gexec
SQL
