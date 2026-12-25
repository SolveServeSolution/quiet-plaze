# Built from cloud/selfhost (compose.yaml says so): the prebuilt worker.js and what runs it.
# glibc (not alpine): workerd needs it. ca-certificates: so the server can reach Google.
FROM node:24-bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY docker/package.json docker/package-lock.json ./
RUN npm ci --omit=dev
COPY worker.js docker/serve.mjs ./
RUN mkdir /data && chown node:node /data
USER node
VOLUME /data
HEALTHCHECK --start-period=30s CMD ["node", "-e", "fetch('http://127.0.0.1:8787/').then((r) => process.exit(r.ok ? 0 : 1), () => process.exit(1))"]
CMD ["node", "serve.mjs"]
