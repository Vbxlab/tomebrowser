# Build stage
FROM rust:latest AS builder
WORKDIR /app
COPY . .
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim
ENV MALLOC_ARENA_MAX=2
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

# Utilisateur non-root (UID 1000 = uid hôte habituel, pour les mounts rw)
RUN useradd -u 1000 -m tomibrowser
RUN mkdir -p /app/data /app/cache && chown -R tomibrowser:tomibrowser /app /data 2>/dev/null || true

WORKDIR /app
COPY --from=builder /app/target/release/tomebrowser /app/tomebrowser
COPY --from=builder /app/config.example.toml /app/config.example.toml
COPY --from=builder /app/static /app/static
RUN chown -R tomibrowser:tomibrowser /app

USER tomibrowser
EXPOSE 8080
VOLUME ["/data/books", "/app/data"]
CMD ["/app/tomebrowser"]