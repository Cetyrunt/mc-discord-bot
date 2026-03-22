FROM rust:latest as builder
WORKDIR /usr/src/bot
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
WORKDIR /usr/src/bot
COPY --from=builder /usr/src/bot/target/release/mc-discord-bot .
COPY .env .
CMD ["./mc-discord-bot"]