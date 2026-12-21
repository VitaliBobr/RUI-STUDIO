FROM node:22-bookworm-slim AS seed
WORKDIR /src
COPY app.js export-check.js ./
RUN node export-check.js /seed

FROM rust:1.100.1-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libx11-dev libxkbcommon-dev libwayland-dev libudev-dev \
    libxrandr-dev libxi-dev libxcursor-dev libxinerama-dev libgl1-mesa-dev \
    && rm -rf /var/lib/apt/lists/*
ENV CARGO_HOME=/opt/cargo
COPY --from=seed /seed /opt/seed
WORKDIR /opt/seed
RUN cargo generate-lockfile && cargo fetch --locked --target x86_64-unknown-linux-gnu \
    && chmod -R a+rX /opt/cargo /opt/seed
COPY worker/entrypoint.sh /usr/local/bin/rui-build
RUN chmod 755 /usr/local/bin/rui-build
WORKDIR /project
ENTRYPOINT ["/usr/local/bin/rui-build"]
