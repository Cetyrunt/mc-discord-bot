use rust_mc_status::ServerData;
use rust_mc_status::{McClient, ServerEdition};
use serenity::all::EditMessage;
use serenity::async_trait;
use serenity::model::gateway::Ready;
use serenity::model::id::ChannelId;
use serenity::prelude::*;
use std::env;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{interval, sleep};

struct Handler;

struct McClientKey;
impl TypeMapKey for McClientKey {
    type Value = Arc<McClient>;
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("[INFO] {} connected!", ready.user.name);

        // Validate and parse environment variables safely
        let channel_id: ChannelId = match env::var("STATUS_CHANNEL_ID") {
            Ok(id_str) => match id_str.parse() {
                Ok(id) => id,
                Err(_) => {
                    eprintln!("[ERROR] STATUS_CHANNEL_ID is invalid");
                    return;
                }
            },
            Err(_) => {
                eprintln!("[ERROR] STATUS_CHANNEL_ID not set");
                return;
            }
        };

        let server_ip = match env::var("SERVER_IP") {
            Ok(ip) => ip,
            Err(_) => {
                eprintln!("[ERROR] SERVER_IP not set");
                return;
            }
        };

        let show_players = env::var("SHOW_PLAYERS")
            .map(|v| v == "true")
            .unwrap_or(false); // optional privacy toggle

        let mc_client = {
            let data_read = ctx.data.read().await;
            match data_read.get::<McClientKey>() {
                Some(client) => client.clone(),
                None => {
                    eprintln!("[ERROR] McClient not found in data");
                    return;
                }
            }
        };

        let http = ctx.http.clone();

        // Send initial message
        let initial_message = match channel_id.say(&http, "Fetching server status...").await {
            Ok(msg) => msg,
            Err(e) => {
                eprintln!("[ERROR] Failed to send initial message: {:?}", e);
                return;
            }
        };

        let message_id = initial_message.id;

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_mins(5)); //5 minute interval
            loop {
                interval.tick().await;

                let status_result = mc_client.ping(&server_ip, ServerEdition::Java).await;

                let message_content = match status_result {
                    Ok(status) => {
                        let mut response = String::new();

                        if show_players {
                            if let ServerData::Java(java) = &status.data {
                                match &java.players.sample {
                                    Some(players) if !players.is_empty() => {
                                        response
                                            .push_str(":busts_in_silhouette: Online players:\n");
                                        for p in players {
                                            response.push_str(&format!("- {}\n", p.name));
                                        }
                                    }
                                    _ => response.push_str("Player list not available"),
                                }
                            }
                        }

                        format!(":green_circle: Server is ONLINE\n{}", response)
                    }
                    Err(_) => ":red_circle: Server is OFFLINE".to_string(),
                };

                if let Err(e) = channel_id
                    .edit_message(
                        &http,
                        message_id,
                        EditMessage::new().content(message_content.clone()),
                    )
                    .await
                {
                    eprintln!("[WARN] Failed to edit status message: {:?}, retrying...", e);
                    sleep(Duration::from_secs(5)).await;
                    let _ = channel_id
                        .edit_message(
                            &http,
                            message_id,
                            EditMessage::new().content(message_content.clone()),
                        )
                        .await;
                }
            }
        });
    }
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let token = match env::var("DISCORD_TOKEN") {
        Ok(t) => t,
        Err(_) => {
            eprintln!("[ERROR] DISCORD_TOKEN not set");
            return;
        }
    };

    let intents = GatewayIntents::empty();

    let mut client = match Client::builder(&token, intents)
        .event_handler(Handler)
        .await
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[ERROR] Failed to create client: {:?}", e);
            return;
        }
    };

    let mc_client = Arc::new(
        McClient::new()
            .with_timeout(Duration::from_secs(5))
            .with_max_parallel(10),
    );

    {
        let mut data = client.data.write().await;
        data.insert::<McClientKey>(mc_client);
    }

    if let Err(e) = client.start().await {
        eprintln!("[ERROR] Client error: {:?}", e);
    }
}
