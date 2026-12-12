FROM node:20-alpine

# Системный ffmpeg — работает на любой архитектуре NAS (x86_64 / ARM64)
RUN apk add --no-cache ffmpeg tini tzdata

WORKDIR /app
COPY package*.json ./
# --ignore-scripts: не качаем ffmpeg-static, используем системный
RUN npm ci --omit=dev --ignore-scripts

COPY . .

ENV NODE_ENV=production \
    DATA_DIR=/data \
    MEDIA_DIR=/volume1 \
    FFMPEG_PATH=/usr/bin/ffmpeg \
    FFPROBE_PATH=/usr/bin/ffprobe

VOLUME ["/data"]
EXPOSE 8200 8888 1900/udp

ENTRYPOINT ["/sbin/tini", "--"]
CMD ["node", "index.js"]
