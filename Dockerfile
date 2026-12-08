# ATOMS — immagine container per Vercel (Container preset).
# Vercel rileva il Dockerfile alla radice quando non rileva altri
# framework e lo esegue come Function HTTP. Il container deve
# ascoltare sulla porta 80 o su quella in PORT.
# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY tests ./tests
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/atoms /usr/local/bin/atoms
ENV PORT=80
EXPOSE 80
CMD ["atoms", "serve"]
