# Open LemonTree — Web 前端容器映像（web-admin）
#
# 多階段建置：node 建置靜態檔 → nginx 提供服務並反向代理 API。
# 建置（context 為 web-admin/）：docker build -t open-lemontree/web:local web-admin

FROM node:22-alpine AS build

WORKDIR /app

COPY package.json package-lock.json ./
RUN npm ci

COPY tsconfig.json vite.config.ts index.html ./
COPY src ./src

RUN npm run build

FROM nginx:alpine AS runtime

COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/dist /usr/share/nginx/html

EXPOSE 80
