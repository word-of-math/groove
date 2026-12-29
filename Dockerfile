# Build the program. The web app is part of it.
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked && cp target/release/groove /usr/local/bin/groove

# Run it on something small. nano is there for "groove edit".
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends nano && rm -rf /var/lib/apt/lists/*
COPY --from=build /usr/local/bin/groove /usr/local/bin/groove
ENV GROOVE_HOME=/data EDITOR=nano
VOLUME /data
EXPOSE 1970
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s CMD groove --json > /dev/null || exit 1
CMD ["groove", "serve"]
