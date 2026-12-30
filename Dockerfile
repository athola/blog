# Base images are pinned by digest. To update one, look up the new digest with
# `docker buildx imagetools inspect <image>:<tag>` and change it here.

# Stage 1: build. rust-toolchain.toml picks the compiler; this image only has to
# provide rustup.
FROM rustlang/rust:nightly-slim@sha256:fb3c339182a7f4cf4af2ea8e0c6659141c66f4438e95a2f3bde11f74e08e8732 AS builder

# Set shell options for proper pipe error handling
SHELL ["/bin/bash", "-o", "pipefail", "-c"]

# Install required packages for building
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    curl \
    build-essential \
    clang \
    && rm -rf /var/lib/apt/lists/*

# Create working directory
WORKDIR /work

# Install the pinned toolchain; it applies to every cargo command in /work
COPY rust-toolchain.toml ./
RUN rustup toolchain install

# Install cargo-leptos and wasm-bindgen-cli (pinned versions for reproducible builds)
# --locked uses each crate's bundled Cargo.lock so yanked transitive deps (e.g. core2 0.4.0) don't break the install.
RUN cargo install --locked cargo-leptos --version 0.3.2 && \
    cargo install --locked wasm-bindgen-cli --version 0.2.120 && \
    rustup target add wasm32-unknown-unknown

# Set environment variables for ring crate build
ENV CC=clang
ENV RING_CORE_PREFIX=ring_core_prefix

# Create analyzed metadata for DigitalOcean buildpack compatibility
RUN mkdir -p /layers && \
    echo '[analyzed]' > /layers/analyzed.toml && \
    echo 'version = "1.0.0"' >> /layers/analyzed.toml && \
    echo '[[analyzed.layers]]' >> /layers/analyzed.toml && \
    echo 'id = "build"' >> /layers/analyzed.toml && \
    echo 'version = "1.0.0"' >> /layers/analyzed.toml && \
    echo 'name = "build"' >> /layers/analyzed.toml

# Copy dependency files first for better caching
COPY Cargo.toml Cargo.lock ./
COPY app/Cargo.toml ./app/
COPY frontend/Cargo.toml ./frontend/
COPY markdown/Cargo.toml ./markdown/
COPY server/Cargo.toml ./server/
COPY shared_utils/Cargo.toml ./shared_utils/

# Copy only source code needed for build
COPY app/ ./app/
COPY frontend/ ./frontend/
COPY markdown/ ./markdown/
COPY server/ ./server/
COPY shared_utils/ ./shared_utils/
COPY public/ ./public/
COPY style/ ./style/
COPY Cargo.toml Cargo.lock ./

# Build the application with optimizations.
# CARGO_BUILD_JOBS=2 limits parallel rustc instances to avoid OOM on
# resource-constrained build runners (e.g. DigitalOcean App Platform).
RUN CARGO_BUILD_JOBS=2 LEPTOS_HASH_FILES=true cargo leptos build --release && \
    echo "Build complete. Verifying binary exists:" && \
    ls -la /work/target/release/server && \
    ls -la /work/target/site/

# Extract build artifacts and purge the multi-GB target/ directory so Kaniko's
# filesystem snapshot fits within DO App Platform's memory budget.
RUN mkdir -p /artifacts && \
    cp /work/target/release/server /artifacts/server && \
    cp /work/target/release/hash.txt /artifacts/hash.txt && \
    cp -R /work/target/site /artifacts/site && \
    cp /work/Cargo.toml /artifacts/Cargo.toml && \
    rm -rf /work/target && \
    echo "Artifacts extracted, target/ purged"

# Stage 2: Runtime Environment - using Ubuntu 24.04 LTS for latest stable support
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09 AS runner

# Cache-busting argument - increment to force rebuild of runner stage
ARG CACHEBUST=4

# Set shell options for proper pipe error handling
SHELL ["/bin/bash", "-o", "pipefail", "-c"]

# Install runtime dependencies and create app user
RUN apt-get update && apt-get install -y --no-install-recommends \
    autossh \
    ca-certificates \
    curl \
    file \
    openssh-client \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -r appuser && useradd -r -g appuser appuser

# Create app directory
WORKDIR /app

# Invalidate cache for COPY operations (depends on CACHEBUST arg)
RUN echo "Cache bust: $CACHEBUST"

# Copy the binary, hash file, site content, and config files from the builder stage.
# Artifacts were extracted to /artifacts/ to avoid Kaniko snapshotting the full target/ dir.
# They stay owned by root, so the running server cannot change its own program.
COPY --from=builder /artifacts/server /app/blog
COPY --from=builder /artifacts/hash.txt /app/hash.txt
COPY --from=builder /artifacts/site /app/site
COPY --from=builder /artifacts/Cargo.toml /app/Cargo.toml

# Ensure the binary is executable and verify it exists
RUN chmod +x /app/blog && \
    echo "Verifying /app/blog exists in runner stage:" && \
    ls -la /app/blog && \
    file /app/blog

# Copy tunnel wrapper script
COPY scripts/tunnel.sh /app/tunnel.sh
RUN chmod 755 /app/tunnel.sh

# The only directory the server can write to: tunnel.sh puts the SSH key here
RUN install -d -o appuser -g appuser -m 700 /app/secrets

# Create an empty .env to avoid noisy "No .env file found" logs in hosted deployments.
RUN touch /app/.env

# Verify the hash file that Leptos hydration expects (generated by cargo-leptos)
# Leptos resolves this as: <dir of executable>/hash.txt (see leptos 0.8.x hydration/mod.rs)
RUN echo "Verifying hash.txt:" && \
    cat /app/hash.txt && \
    test -s /app/hash.txt || (echo "FATAL: hash.txt is empty" && exit 1)

# Switch to non-root user
USER appuser

# Set environment variables for production
ENV RUST_ENV="production"
ENV LEPTOS_SITE_ADDR="0.0.0.0:8080"
ENV LEPTOS_SITE_ROOT="site"
ENV LEPTOS_HASH_FILES="true"
ENV LEPTOS_RELOAD_PORT="3001"
ENV PORT="8080"

# Expose port (DigitalOcean App Platform uses 8080)
EXPOSE 8080

# Run the tunnel wrapper which starts SSH tunnel then the application
CMD ["/app/tunnel.sh"]
