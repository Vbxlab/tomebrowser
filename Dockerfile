# Build stage
FROM rust:1.82-bookworm AS builder
WORKDIR /app
COPY . .
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/tomebrowser /app/tomebrowser
COPY --from=builder /app/config.example.toml /app/config.example.toml
EXPOSE 8080
VOLUME ["/data/books", "/app/data"]
CMD ["/app/tomebrowser"]