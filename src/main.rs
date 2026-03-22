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
use tokio::sync::RwLock;
use tokio::time::sleep;

struct Handler;

struct McClientKey;
impl TypeMapKey for McClientKey {
    type Value = Arc<McClient>;
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("{} is connected!", ready.user.name);

        let channel_id: ChannelId = env::var("STATUS_CHANNEL_ID")
            .expect("Expected STATUS_CHANNEL_ID in .env")
            .parse()
            .expect("Invalid CHANNEL_ID");

        let mc_client = {
            let data_read = ctx.data.read().await;
            data_read
                .get::<McClientKey>()
                .expect("McClient not found")
                .clone()
        };

        let http = ctx.http.clone();

        let initial_message = match channel_id.say(&http, "Fetching server status...").await {
            Ok(msg) => msg,
            Err(e) => {
                eprintln!("Failed to send initial message: {:?}", e);
                return;
            }
        };

        let message_id = initial_message.id;

        // Keep track of last sent message
        let last_message = Arc::new(RwLock::new(String::new()));
        let last_message_clone = last_message.clone();
        let mc_client_clone = mc_client.clone();

        tokio::spawn(async move {
            loop {
                // Poll the server
                let server_ip = match env::var("SERVER_IP") {
                    Ok(ip) => ip,
                    Err(_) => {
                        eprintln!("SERVER_IP not set in environment");
                        sleep(Duration::from_secs(5)).await;
                        continue;
                    }
                };

                let status_result = mc_client_clone.ping(&server_ip, ServerEdition::Java).await;

                let message_content = match status_result {
                    Ok(status) => {
                        let mut response = String::new();

                        if let ServerData::Java(java) = &status.data {
                            match &java.players.sample {
                                Some(players) if !players.is_empty() => {
                                    response.push_str(":busts_in_silhouette: - Online players:\n");
                                    for p in players {
                                        response.push_str(&format!("- {}\n", p.name));
                                    }
                                }
                                _ => {
                                    match status.players() {
                                        Some((online, _)) if online == 0 => {
                                            response.push_str(":cry: - Nobody Online\n");
                                        }
                                        _ => response.push_str("Player list not available"),
                                    }
                                }
                            }
                        }

                        format!(":green_circle: - Server is ONLINE\n{}", response)
                    }
                    Err(_) => ":red_circle: - Server is OFFLINE".to_string(),
                };

                // Only update Discord if content changed
                let mut last = last_message_clone.write().await;
                if *last != message_content {
                    if let Err(e) = channel_id
                        .edit_message(
                            &http,
                            message_id,
                            EditMessage::new().content(&message_content),
                        )
                        .await
                    {
                        eprintln!("Failed to edit status message: {:?}", e);
                    } else {
                        *last = message_content;
                    }
                }

                sleep(Duration::from_secs(5)).await; // still poll to detect changes
            }
        });
    }
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let token = env::var("DISCORD_TOKEN").expect("DISCORD_TOKEN not set");

    let intents = GatewayIntents::empty();

    let mut client = Client::builder(&token, intents)
        .event_handler(Handler)
        .await
        .expect("Error creating client");

    let mc_client = Arc::new(
        McClient::new()
            .with_timeout(Duration::from_secs(5))
            .with_max_parallel(10),
    );

    {
        let mut data = client.data.write().await;
        data.insert::<McClientKey>(mc_client);
    }

    if let Err(why) = client.start().await {
        println!("Client error: {:?}", why);
    }
}
