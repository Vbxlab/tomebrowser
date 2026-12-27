# Build stage
FROM rust:latest AS builder
WORKDIR /app
COPY . .
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim
ENV MALLOC_ARENA_MAX=2
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/tomebrowser /app/tomebrowser
COPY --from=builder /app/config.example.toml /app/config.example.toml
COPY --from=builder /app/static /app/static
EXPOSE 8080
VOLUME ["/data/books", "/app/data"]
CMD ["/app/tomebrowser"]