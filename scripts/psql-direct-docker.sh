#!/bin/sh
# 本機無 psql 時的直連 client；使用獨立 ephemeral container，不經 docker compose exec。
set -eu
exec docker run -i --rm --network host \
  -e PGPASSWORD -e PGOPTIONS \
  postgres:16-alpine psql "$@"
