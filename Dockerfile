# Stage 1: Validate licenses, typecheck, run unit tests, build SPA bundle, and export curriculum
FROM node:24-alpine AS web-builder
WORKDIR /build

COPY package.json package-lock.json ./
RUN npm ci --ignore-scripts --no-audit --no-fund

COPY index.html tsconfig.json vite.config.ts ./
COPY public ./public
COPY src ./src
COPY scripts ./scripts
RUN npm run lint:licenses && npm run lint && npm test && npm run build

# Stage 2: Compile a static musl Rust single binary with embedded frontend assets & curriculum
FROM rust:alpine AS rust-builder
RUN apk add --no-cache build-base
WORKDIR /build

ARG LINGOLEVEL_BUILD_COMMIT=unknown
ENV LINGOLEVEL_BUILD_COMMIT=${LINGOLEVEL_BUILD_COMMIT}

COPY backend/Cargo.toml backend/Cargo.lock backend/build.rs ./backend/
COPY backend/src ./backend/src
COPY --from=web-builder /build/dist ./dist
COPY --from=web-builder /build/backend/generated ./backend/generated

RUN TARGET="$(rustc -vV | sed -n 's/^host: //p')" \
    && RUSTFLAGS="-C target-feature=+crt-static -D warnings" \
       cargo build --release --locked --manifest-path backend/Cargo.toml --target "${TARGET}" \
    && cp "/build/backend/target/${TARGET}/release/lingolevel" /build/lingolevel \
    && strip /build/lingolevel

# Stage 3: Shell-less, non-root, --read-only compatible scratch runtime image
FROM scratch

USER 65532:65532
ENV BIND_HOST=0.0.0.0
ENV PORT=59100

COPY --from=rust-builder /build/lingolevel /lingolevel

EXPOSE 59100
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
  CMD ["/lingolevel", "--healthcheck"]
ENTRYPOINT ["/lingolevel"]
