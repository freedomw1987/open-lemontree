FROM node:22-alpine
WORKDIR /app
COPY package.json lib.mjs server.mjs ./
ENV NODE_ENV=production PORT=9100 RECORD_FILE=/data/records.jsonl
RUN mkdir -p /data && chown -R node:node /app /data
USER node
EXPOSE 9100
VOLUME ["/data"]
CMD ["node", "server.mjs"]
