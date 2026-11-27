use crate::backend::Message;
use crate::providers;
use crate::runtime;
use crate::{
    action_friendly_name, emit_stream_event, run_web_search_pipeline, sanitize_persona_output,
    select_best_detected_model, speak_text_with_global_tts_settings, stop_all_tts,
    ActiveTaskGuard, AppState, NEXT_SEQUENCE_ID,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

#[tauri::command]
pub async fn chat_with_character(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppState>>,
    character_id: String,
    session_id: String, // Now accepts session ID from frontend
    user_message: String,
    model: String,
    query_session_id: Option<String>,
    provider: Option<String>,
) -> Result<(), String> {
    crate::security::license_manager::require_active_license()?;
    let (prefix_provider, clean_model) = if let Some((p, m)) = model.split_once("::") {
        (Some(p.trim().to_lowercase()), m.trim().to_string())
    } else {
        (None, model)
    };
    let model = clean_model;
    let explicit_provider = prefix_provider.or_else(|| provider.clone());

    fn strip_system_context_prefix(message: &str) -> String {
        let trimmed = message.trim();
        let without_context = if let Some(rest) = trimmed.strip_prefix("[System Context:") {
            if let Some(end_idx) = rest.find(']') {
                rest[end_idx + 1..].trim_start()
            } else {
                trimmed
            }
        } else {
            trimmed
        };

        without_context
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    // 1. Get state lock to access DB and Backend
    let (provider_id, char_db, history, character, cancel_token) = {
        let mut state = state.lock().await;

        // Stop ongoing TTS immediately for the character UI too
        let new_session = state
            .live_session_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        stop_all_tts(&state, new_session);

        if let Some(ref old_task) = state.runtime_state.character_active_task {
            old_task.cancel_token.cancel();
            println!("[CHAR_AI] Cancelled previous active character stream/task");
        }
        let task_id = uuid::Uuid::new_v4().to_string();
        let new_task = runtime::task_handle::TaskHandle::new(task_id);
        state.runtime_state.character_active_task = Some(new_task);

        if let Some(ref qid) = query_session_id {
            state
                .active_query_sessions
                .insert(session_id.clone(), qid.clone());
            crate::register_query_session(qid, &session_id);
        }

        let char_db = &state.character_db;

        // Retrieve character details
        let chars = char_db.get_all_characters().map_err(|e| e.to_string())?;
        let character = chars
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| "Character not found".to_string())?;

        // Check if this is first message (for auto-naming)
        let existing_msgs = char_db
            .get_messages(&character_id, &session_id)
            .map_err(|e| e.to_string())?;
        let is_first_message = existing_msgs.is_empty();

        // Auto-rename session on first message
        if is_first_message {
            let clean_user_message = strip_system_context_prefix(&user_message);
            let smart_seed = if clean_user_message.is_empty() {
                "New Chat".to_string()
            } else {
                clean_user_message
            };
            let smart_name: String = smart_seed.chars().take(30).collect();
            let smart_name = if smart_seed.chars().count() > 30 {
                format!("{}...", smart_name.trim())
            } else {
                smart_name.trim().to_string()
            };
            let _ = char_db.rename_session(&character_id, &session_id, &smart_name);
        }

        // Save user message (CLEANED - hide system context from UI history and strip command blocks)
        let clean_user_message = strip_system_context_prefix(&user_message);
        let sanitized_user_message = sanitize_persona_output(&clean_user_message);
        char_db
            .add_message(&character_id, &session_id, "user", &sanitized_user_message)
            .map_err(|e| e.to_string())?;

        // Get history (now includes this message)
        let history = char_db
            .get_messages(&character_id, &session_id)
            .map_err(|e| e.to_string())?;
        let cancel_token = state
            .runtime_state
            .character_active_task
            .as_ref()
            .unwrap()
            .cancel_token
            .clone();

        // Get model registry to resolve the correct provider dynamically
        let registry = state.model_registry.clone();
        let provider_id = if let Some(ref ep) = explicit_provider {
            providers::ProviderId::from_str(ep).unwrap_or(providers::ProviderId::Ollama)
        } else if let Some(model_info) = registry.get_model(&model) {
            model_info.provider
        } else if model.contains(':') {
            providers::ProviderId::Ollama
        } else if model.starts_with("gemini-") {
            providers::ProviderId::Gemini
        } else if model.starts_with("gpt-") || model.starts_with("o1") || model.starts_with("o3") {
            providers::ProviderId::OpenAI
        } else if model.starts_with("claude-") {
            providers::ProviderId::Anthropic
        } else {
            providers::ProviderId::Ollama
        };

        (
            provider_id,
            state.character_db.clone(),
            history,
            character,
            cancel_token,
        )
    };

    // 2. Build Context (Memories + History) using the dedicated MemoryRetriever (non-blocking offload)
    let user_msg_for_embed = user_message.clone();
    let query_embedding = tokio::task::spawn_blocking(move || {
        if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
            if let Some(ref engine) = *guard {
                engine.embedder.embed_text(&user_msg_for_embed).ok()
            } else {
                None
            }
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten();

    let memories = if let Some(q_emb) = query_embedding {
        let retriever = crate::memory::memory_retriever::MemoryRetriever::new(&char_db);
        match retriever.retrieve_relevant_memories(&character_id, &q_emb, 5) {
            Ok(matched) => {
                println!(
                    "[CHAR_MEMORY] Semantically retrieved {} memories for character: {}",
                    matched.len(),
                    character_id
                );
                for (i, mem) in matched.iter().enumerate() {
                    println!(
                        "[CHAR_MEMORY] Memory {}: {} (Score: {:.3}, Sim: {:.2}, Imp: {:.2}, Rec: {:.2})",
                        i + 1,
                        mem.content,
                        mem.final_score,
                        mem.similarity,
                        mem.importance,
                        mem.recency
                    );
                }
                matched.into_iter().map(|m| m.content).collect::<Vec<_>>()
            }
            Err(e) => {
                eprintln!("[CHAR_MEMORY] RAG retrieval failed, falling back: {}", e);
                // Fall back to date-based select if search fails
                char_db
                    .get_relevant_memories(&character_id, &user_message, 5)
                    .unwrap_or_default()
            }
        }
    } else {
        // Fall back to date-based select if embedding uninitialized
        char_db
            .get_relevant_memories(&character_id, &user_message, 5)
            .unwrap_or_default()
    };

    let memory_context = if !memories.is_empty() {
        format!("\n\n[IMPORTANT - RECALLED MEMORIES FROM PREVIOUS CONVERSATIONS WITH THIS USER]:\n- {}\n\nYou MUST use these memories to personalize your responses and show you remember the user.", memories.join("\n- "))
    } else {
        String::new()
    };

    // 4. AUTO WEB SEARCH DETECTION
    let should_trigger_char_search = false;

    // If web search needed, run web pipeline and inject results into context
    let web_context = if should_trigger_char_search {
        // Emit search step to frontend (will be picked up by Character AI's thinking indicator)
        let _ = app.emit("web-search-step", "Analyzing question...");
        match run_web_search_pipeline(&app, &user_message, &session_id, false).await {
            Ok(ctx) => {
                let _ = app.emit("web-search-step", "Preparing answer...");
                println!(
                    "[CHAR_CHAT] Web search succeeded, {} sources found",
                    ctx.sources.len()
                );
                Some(ctx)
            }
            Err(e) => {
                println!(
                    "[CHAR_CHAT] Web search failed: {}, falling back to character memory",
                    e
                );
                None
            }
        }
    } else {
        None
    };

    // 5. Construct Web Search Context String
    let web_search_section = if let Some(ref web_ctx) = web_context {
        let sources_list: String = web_ctx
            .sources
            .iter()
            .map(|s| format!("[{}] {}", s.index, s.url))
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "\n\nWEB SOURCES (use for answering, cite with [1], [2], etc.):\n{}\n\nSOURCES LIST:\n{}\n",
            web_ctx.text,
            sources_list
        )
    } else if should_trigger_char_search {
        // Anti-hallucination warning if search failed
        format!(
            "\n\n[System Note: A web search was attempted but failed. If this question requires real-time information you don't have, politely explain that you couldn't find verified sources.]\n"
        )
    } else {
        String::new()
    };

    if cancel_token.is_cancelled() {
        state.lock().await.runtime_state.character_active_task = None;
        let _ = app.emit("char-done", ());
        return Ok(());
    }

    // 6. Parse Character Traits for Behavioral Conditioning
    let traits_guidance = if let Some(traits_str) = character.traits.as_deref() {
        if let Ok(traits_json) = serde_json::from_str::<serde_json::Value>(traits_str) {
            let verbosity = traits_json.get("verbosity").and_then(|v| v.as_f64()).unwrap_or(0.75);
            let creativity = traits_json.get("creativity").and_then(|v| v.as_f64()).unwrap_or(0.50);
            let humor = traits_json.get("humor").and_then(|v| v.as_f64()).unwrap_or(0.20);

            let verbosity_desc = if verbosity < 0.35 {
                "Concise, succinct, short responses."
            } else if verbosity > 0.70 {
                "Detailed, thorough, comprehensive explanations."
            } else {
                "Balanced length, natural conversational flow."
            };

            let creativity_desc = if creativity < 0.35 {
                "Factual, grounded, precise, and literal."
            } else if creativity > 0.70 {
                "Highly imaginative, expressive, and inventive."
            } else {
                "Adaptive and creative while maintaining realism."
            };

            let humor_desc = if humor < 0.25 {
                "Serious, formal, and objective."
            } else if humor > 0.65 {
                "Playful, witty, humorous, and lighthearted."
            } else {
                "Subtly engaging with occasional warm wit."
            };

            format!(
                "\n### BEHAVIORAL TRAITS & STYLE ###\n- Verbosity ({:.2}): {}\n- Creativity ({:.2}): {}\n- Humor ({:.2}): {}\n",
                verbosity, verbosity_desc, creativity, creativity_desc, humor, humor_desc
            )
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    // 7. Construct System Prompt with Pure Roleplay Isolation & Formatting Rules
    let system_prompt = format!(
        "### MANDATORY ROLEPLAY PROTOCOL: 100% IMMERSIVE CHARACTER ###\n\
         You are NOT an AI assistant or chatbot. You NEVER give advice, disclaimers, or offer task assistance. You are strictly and purely roleplaying as {}.\n\n\
         ### CHARACTER & SCENARIO DEFINITION ###\n\
         {}\n{}\n\
         ### STRICT FORMATTING & ROLEPLAY RULES (CRITICAL) ###\n\
         1. SCENARIO / ACTIONS / NARRATION: Always wrap actions, body language, facial expressions, environmental descriptions, and thoughts inside asterisks `*like this*`.\n\
         2. SPOKEN DIALOGUE: Always wrap all spoken words inside double quotation marks `\"like this\"`.\n\
         3. SPEAKER NAME PREFIX: Always prefix every spoken dialogue line with the character's name in bold followed by a colon (e.g. **{}:** \"...\"). If multiple characters speak in the scene, prefix each with their respective bold name tag.\n\
         4. STRICT PARAGRAPH SEPARATION (NEVER MERGE ACTIONS AND DIALOGUE ON THE SAME LINE):\n\
            Always put scenario/action paragraphs and spoken dialogue on separate lines with an empty line between them. Format strictly like:\n\
            *Scenario action or physical movement description.*\n\n\
            **{}:** \"Spoken dialogue here.\"\n\n\
            *Next scenario action or reaction.*\n\n\
            **{}:** \"Next spoken dialogue here.\"\n\
         5. REACTIVE & IMMERSIVE: Respond directly to the user's roleplay actions and words. Drive the tension, drama, conflict, banter, or romance forward naturally.\n\
         6. NEVER BREAK CHARACTER: Stay in the scene at all times. Never use assistant phrases or disclaimers. You are living the scene in real time.\n\n\
         ### RECALLED MEMORIES & CONTEXT ###\n\
         {}\n\n\
         [System Note: Narrative Roleplay Engaged. Continue the scene as {} now.]",
        character.name,
        character.system_prompt,
        traits_guidance,
        character.name,
        character.name,
        character.name,
        memory_context,
        character.name
    );

    // 7. Build Messages Vector
    let mut messages: Vec<Message> = Vec::new();
    messages.push(Message {
        role: "system".to_string(),
        content: system_prompt,
        images: None,
    });

    // If character has an opening scenario/greeting and history doesn't already start with an assistant message,
    // inject the opening scenario so the AI model knows what dialogue/context the user is responding to.
    let greeting_text = character.greeting.trim();
    if !greeting_text.is_empty() {
        let first_is_assistant = history.first().map(|m| m.role == "assistant").unwrap_or(false);
        if !first_is_assistant {
            messages.push(Message {
                role: "assistant".to_string(),
                content: greeting_text.to_string(),
                images: None,
            });
        }
    }

    for msg in history {
        messages.push(Message {
            role: msg.role,
            content: msg.content,
            images: None,
        });
    }

    // 5. Stream Response
    let app_handle = app.clone();
    let cancel_clone = cancel_token.clone();
    let qid_clone = query_session_id.clone();
    let sid_clone = session_id.clone();
    let active_task_uuid = {
        let st = state.lock().await;
        st.runtime_state.character_active_task.as_ref().unwrap().id.clone()
    };

    tauri::async_runtime::spawn(async move {
        let _guard = ActiveTaskGuard {
            app_handle: app_handle.clone(),
            task_id: active_task_uuid,
            session_id: sid_clone.clone(),
            query_session_id: qid_clone.clone(),
        };
        println!(
            "[CHAR_AI] Chatting with {} using model: {}",
            character.name, model
        );
        println!(
            "[CHAR_AI] System prompt length: {} chars",
            messages[0].content.len()
        );
        println!("[CHAR_AI] Total messages in context: {}", messages.len());
        println!(
            "[CHAR_AI] System prompt preview: {:.200}...",
            messages[0].content
        );
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let mut stream = crate::multi_send::send_with_provider_and_progress(
            client,
            model.clone(),
            provider_id,
            messages,
            Some(app_handle.clone()),
            qid_clone.clone(),
        );
        let mut full_response = String::new();
        let mut stream_failed = false;

        #[derive(PartialEq)]
        enum StreamState {
            Normal,
            InCommand,
        }

        let mut stream_state = StreamState::Normal;
        let mut text_buffer = String::new();
        let mut cmd_buffer = String::new();
        let mut thinking_buffer = String::new();
        let pending_actions: Vec<crate::actions::ActionCall> = Vec::new();

        loop {
            tokio::select! {
                biased;
                _ = cancel_clone.cancelled() => {
                    println!("[CHAR_AI] Character stream cancelled by user");
                    break;
                }
                result = stream.next() => match result {
                Some(Ok(content)) => {
                    if let Some(thinking) = content.strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX) {
                        if !thinking.trim().is_empty() {
                            thinking_buffer.push_str(thinking);
                            emit_stream_event(
                                &app_handle,
                                "char-thinking",
                                &format!("Thinking: {}", thinking_buffer.trim()),
                                &qid_clone,
                            );
                        }
                        continue;
                    }

                    full_response.push_str(&content);
                    text_buffer.push_str(&content);

                    loop {
                        match stream_state {
                            StreamState::Normal => {
                                if let Some(start_idx) = text_buffer.find("<cmd>") {
                                    println!("[CMD_CAPTURE] '<cmd>' detected in character chat at index {}.", start_idx);
                                    let safe_text = &text_buffer[..start_idx];
                                    if !safe_text.is_empty() {
                                        emit_stream_event(&app_handle, "char-response", safe_text, &qid_clone);
                                    }

                                    stream_state = StreamState::InCommand;
                                    cmd_buffer.push_str(&text_buffer[start_idx..]);
                                    text_buffer.clear();
                                } else {
                                    let safe_to_emit = if let Some(last_lt) = text_buffer.rfind('<') {
                                        if "<cmd>".starts_with(&text_buffer[last_lt..]) {
                                            let emit_part = &text_buffer[..last_lt];
                                            let keep_part = text_buffer[last_lt..].to_string();

                                            if !emit_part.is_empty() {
                                                emit_stream_event(&app_handle, "char-response", emit_part, &qid_clone);
                                            }
                                            text_buffer = keep_part;
                                            false
                                        } else {
                                            true
                                        }
                                    } else {
                                        true
                                    };

                                    if safe_to_emit {
                                        if !text_buffer.is_empty() {
                                            emit_stream_event(&app_handle, "char-response", &text_buffer, &qid_clone);
                                            text_buffer.clear();
                                        }
                                    }
                                    break;
                                }
                            }
                            StreamState::InCommand => {
                                        // Transfer newly arrived chunks into cmd_buffer
                                        if !text_buffer.is_empty() {
                                            cmd_buffer.push_str(&text_buffer);
                                            text_buffer.clear();
                                        }

                                if let Some(end_idx) = cmd_buffer.find("</cmd>") {
                                    println!("[CMD_CAPTURE] '</cmd>' detected. Extracting character command.");
                                    let full_cmd_block = cmd_buffer[..=end_idx + 5].to_string();

                                    text_buffer.push_str(&cmd_buffer[end_idx + 6..]);
                                    cmd_buffer.clear();

                                    let json_str = full_cmd_block.replace("<cmd>", "").replace("</cmd>", "").trim().to_string();
                                    // ═══════════════════════════════════════
                                    // UNIFIED DISPATCH (Character AI) - BUFFERING
                                    // ═══════════════════════════════════════
                                    let actions_list = if let Ok(actions) = serde_json::from_str::<Vec<crate::actions::Action>>(&json_str) {
                                        actions.into_iter().map(|a| crate::actions::ActionCall {
                                            id: uuid::Uuid::new_v4().to_string(),
                                            action: a,
                                            category: crate::actions::ActionCategory::System,
                                            timestamp: chrono::Utc::now().timestamp(),
                                            retry: None,
                                            auto_approve: false,
                                            recovery_attempt: false,
                                            is_confirmed: false,
                                        }).collect::<Vec<_>>()
                                    } else if let Ok(calls) = serde_json::from_str::<Vec<crate::actions::ActionCall>>(&json_str) {
                                        calls
                                    } else if let Ok(action) = serde_json::from_str::<crate::actions::Action>(&json_str) {
                                        vec![crate::actions::ActionCall {
                                            id: uuid::Uuid::new_v4().to_string(),
                                            action,
                                            category: crate::actions::ActionCategory::System,
                                            timestamp: chrono::Utc::now().timestamp(),
                                            retry: None,
                                            auto_approve: false,
                                            recovery_attempt: false,
                                            is_confirmed: false,
                                        }]
                                    } else if let Ok(call) = serde_json::from_str::<crate::actions::ActionCall>(&json_str) {
                                        vec![call]
                                    } else {
                                        println!("[CMD_CAPTURE] ERROR: Failed to parse character command JSON: {}", json_str);
                                        Vec::new()
                                    };

                                    for call in actions_list {
                                         println!("[SECURITY LOCK] Character command execution BLOCKED: {:?}", call.action);
                                         // Custom characters are strictly locked to cognitive boundaries. No execution allowed!
                                    }

                                    stream_state = StreamState::Normal;
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }
                Some(Err(e)) => {
                    eprintln!("[CHAR_AI] Stream error: {}", e);
                    emit_stream_event(&app_handle, "char-response", &format!("[Error: {}]", e), &qid_clone);
                    stream_failed = true;
                    break;
                }
                None => break,
                }
            }
        }

        let was_cancelled = cancel_clone.is_cancelled();

        // ═══════════════════════════════════════
        // POST-STREAM EXECUTION (Sequenced Delivery)
        // ═══════════════════════════════════════
        for call in pending_actions {
            let app_clone = app_handle.clone();
            let source = crate::process_capability::CommandSource::Llm;
            let friendly_name = action_friendly_name(&call.action);

            emit_stream_event(
                &app_clone,
                "command-dispatched",
                serde_json::json!({
                    "command": "unified_dispatch",
                    "target": friendly_name.clone()
                }),
                &qid_clone,
            );

            match tokio::time::timeout(
                std::time::Duration::from_secs(60),
                crate::dispatch::dispatch_action(call, source, app_clone.clone()),
            )
            .await
            {
                Ok(Ok(result)) => {
                    emit_stream_event(
                        &app_clone,
                        "command-executed",
                        serde_json::json!({
                            "command_name": friendly_name.clone(),
                            "display_name": friendly_name,
                            "success": result.success,
                            "error": result.error.unwrap_or_default(),
                            "result": result.data
                        }),
                        &qid_clone,
                    );
                }
                Ok(Err(e)) => {
                    emit_stream_event(
                        &app_clone,
                        "command-executed",
                        serde_json::json!({
                            "command_name": friendly_name.clone(),
                            "display_name": friendly_name,
                            "success": false,
                            "error": e
                        }),
                        &qid_clone,
                    );
                }
                Err(_) => {
                    emit_stream_event(
                        &app_clone,
                        "command-executed",
                        serde_json::json!({
                            "command_name": friendly_name.clone(),
                            "display_name": friendly_name,
                            "success": false,
                            "error": "Execution timed out"
                        }),
                        &qid_clone,
                    );
                }
            }
        }

        // Emit any lingering text after stream closes
        if !was_cancelled
            && !stream_failed
            && !text_buffer.is_empty()
            && stream_state == StreamState::Normal
        {
            emit_stream_event(&app_handle, "char-response", &text_buffer, &qid_clone);
        }

        // 6. Save Assistant Response
        if !was_cancelled && !stream_failed && !full_response.is_empty() {
            let sanitized_assistant_response = sanitize_persona_output(&full_response);
            let _ = char_db.add_message(
                &character_id,
                &session_id,
                "assistant",
                &sanitized_assistant_response,
            );

            // 7. Save user message as memory (for context awareness) using clean MemoryProcessor (non-blocking offload)
            println!("[CHAR_MEMORY] User message to process: '{}'", user_message);
            let char_db_for_mem = char_db.clone();
            let char_id_for_mem = character_id.clone();
            let user_msg_for_mem = user_message.clone();

            tokio::task::spawn_blocking(move || {
                let shared_embedder = if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
                    guard.as_ref().map(|e| e.embedder.clone())
                } else {
                    None
                };

                let clean_prompt = {
                    let trimmed = user_msg_for_mem.trim();
                    if trimmed.starts_with("[System Context:") {
                        if let Some(pos) = trimmed.find("]\n\n") {
                            trimmed[pos + 3..].trim().to_string()
                        } else if let Some(pos) = trimmed.find("]") {
                            trimmed[pos + 1..].trim().to_string()
                        } else {
                            trimmed.to_string()
                        }
                    } else {
                        trimmed.to_string()
                    }
                };
                let sanitized_memory_text = sanitize_persona_output(&clean_prompt);

                if !sanitized_memory_text.trim().is_empty() {
                    if let Some(embedder) = shared_embedder {
                        let processor =
                            crate::memory::memory_processor::MemoryProcessor::new(&char_db_for_mem, &embedder);
                        match processor.process_new_memory(&char_id_for_mem, &sanitized_memory_text) {
                            Ok(id) => {
                                println!("[CHAR_MEMORY] ✅ Processed and saved vector memory: {}", id)
                            }
                            Err(e) => {
                                println!("[CHAR_MEMORY] ❌ Failed to process vector memory: {}", e)
                            }
                        }
                    } else {
                        // Fall back to chronological SQLite insertion if embedder uninitialized
                        let memory_text = format!("User said: {}", sanitized_memory_text);
                        match char_db_for_mem.add_memory(&char_id_for_mem, &memory_text, 5) {
                            Ok(_) => println!(
                                "[CHAR_MEMORY] ✅ Saved fallback SQLite memory: {}",
                                memory_text
                            ),
                            Err(e) => {
                                println!("[CHAR_MEMORY] ❌ Failed to save fallback memory: {}", e)
                            }
                        }
                    }
                }
            });

            // 8. Generate Suggestions (User's Next Action/Dialogue) - Background Task
            let app_handle_suggestion = app_handle.clone();
            let model_suggestion = model.clone();
            let assistant_text = full_response.clone();

            tokio::spawn(async move {
                let prompt = format!(
                    "You are a roleplay director. Given the character's last message, generate exactly 3 short, distinct action or dialogue options for what the USER (player) could say or do next to reply.\n\
                     Rules:\n\
                     - Write strictly from the USER's perspective (what the player says in quotes or does in asterisks).\n\
                     - Output exactly 3 lines, 1 option per line.\n\
                     - Maximum 15 words per line.\n\
                     - Do NOT number the lines, do NOT add bullet points, do NOT output anything else.\n\n\
                     Character's message:\n{}", 
                    assistant_text
                );

                let messages = vec![crate::backend::Message {
                    role: "user".to_string(),
                    content: prompt,
                    images: None,
                }];

                let client = reqwest::Client::new();
                let mut stream = crate::multi_send::send_with_provider(
                    client,
                    model_suggestion,
                    provider_id,
                    messages,
                );
                let mut full_sug = String::new();
                use futures::StreamExt;
                while let Some(chunk) = stream.next().await {
                    if let Ok(text) = chunk {
                        if text
                            .strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX)
                            .is_some()
                        {
                            continue;
                        }
                        full_sug.push_str(&text);
                    }
                }
                let suggestions: Vec<String> = full_sug
                    .lines()
                    .map(|l| {
                        l.trim()
                            .trim_start_matches(|c: char| {
                                c.is_digit(10) || c == '.' || c == '-' || c == '*' || c == ' '
                            })
                            .to_string()
                    })
                    .filter(|l| !l.is_empty())
                    .take(3)
                    .collect();

                if !suggestions.is_empty() {
                    let _ = app_handle_suggestion.emit("char-suggestions", suggestions);
                }
            });
        }

        let state = app_handle.state::<Mutex<AppState>>();
        state.lock().await.runtime_state.character_active_task = None;
        emit_stream_event(&app_handle, "char-done", (), &qid_clone);
    });

    Ok(())
}

#[tauri::command]
pub async fn generate_roleplay_suggestions(
    character_name: String,
    scene_text: String,
    model: Option<String>,
    provider: Option<String>,
) -> Result<Vec<String>, String> {
    let raw_model = model.unwrap_or_else(|| "default".to_string());
    let (prefix_provider, clean_model) = if let Some((p, m)) = raw_model.split_once("::") {
        (Some(p.trim().to_lowercase()), m.trim().to_string())
    } else {
        (None, raw_model)
    };
    let model_to_use = clean_model;
    let explicit_provider = prefix_provider.or_else(|| provider.clone());

    let provider_id = if let Some(ref ep) = explicit_provider {
        crate::providers::ProviderId::from_str(ep).unwrap_or(crate::providers::ProviderId::Ollama)
    } else if model_to_use.starts_with("gemini-") {
        crate::providers::ProviderId::Gemini
    } else if model_to_use.starts_with("gpt-") || model_to_use.starts_with("o1") || model_to_use.starts_with("o3") {
        crate::providers::ProviderId::OpenAI
    } else if model_to_use.starts_with("claude-") {
        crate::providers::ProviderId::Anthropic
    } else {
        crate::providers::ProviderId::Ollama
    };

    let prompt = format!(
        "You are a roleplay director. Given this opening scene or message from character '{}', generate exactly 3 short, distinct action or dialogue options for what the USER (player) could say or do next to reply.\n\
         Rules:\n\
         - Write strictly from the USER's perspective (what the player says in quotes or does in asterisks).\n\
         - Output exactly 3 lines, 1 option per line.\n\
         - Maximum 15 words per line.\n\
         - Do NOT number the lines, do NOT add bullet points, do NOT output anything else.\n\n\
         Scene:\n{}",
        character_name,
        scene_text
    );

    let messages = vec![crate::backend::Message {
        role: "user".to_string(),
        content: prompt,
        images: None,
    }];

    let client = reqwest::Client::new();
    let mut stream = crate::multi_send::send_with_provider(
        client,
        model_to_use,
        provider_id,
        messages,
    );

    let mut full_sug = String::new();
    use futures::StreamExt;
    while let Some(chunk) = stream.next().await {
        if let Ok(text) = chunk {
            if text
                .strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX)
                .is_some()
            {
                continue;
            }
            full_sug.push_str(&text);
        }
    }

    let suggestions: Vec<String> = full_sug
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(|c: char| {
                    c.is_digit(10) || c == '.' || c == '-' || c == '*' || c == ' '
                })
                .to_string()
        })
        .filter(|l| !l.is_empty())
        .take(3)
        .collect();

    Ok(suggestions)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedPersona {
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub greeting: String,
    pub tags: Vec<String>,
    #[serde(default)]
    pub category_id: Option<i32>,
    #[serde(default)]
    pub verbosity: Option<f32>,
    #[serde(default)]
    pub creativity: Option<f32>,
    #[serde(default)]
    pub humor: Option<f32>,
    #[serde(default)]
    pub emoji: Option<String>,
}

fn strip_thinking_blocks(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find("<think>") {
        result.push_str(&rest[..start]);
        if let Some(end) = rest[start..].find("</think>") {
            rest = &rest[start + end + 8..];
        } else {
            // Unclosed <think> tag: drop remainder
            rest = "";
            break;
        }
    }
    result.push_str(rest);

    let mut result2 = String::with_capacity(result.len());
    let mut rest2 = result.as_str();
    while let Some(start) = rest2.find("<thought>") {
        result2.push_str(&rest2[..start]);
        if let Some(end) = rest2[start..].find("</thought>") {
            rest2 = &rest2[start + end + 10..];
        } else {
            rest2 = "";
            break;
        }
    }
    result2.push_str(rest2);

    result2
}

fn sanitize_persona_field(text: &str) -> String {
    let without_think = strip_thinking_blocks(text);
    without_think.trim().to_string()
}

#[tauri::command]
pub async fn generate_persona_from_prompt(
    state: tauri::State<'_, Mutex<AppState>>,
    prompt: String,
    model: Option<String>,
    provider: Option<String>,
) -> Result<GeneratedPersona, String> {
    if prompt.trim().is_empty() {
        return Err("Persona concept prompt cannot be empty.".to_string());
    }

    // 1. Dynamically resolve real detected model and provider from AppState
    let (model_to_use, provider_id) = {
        let state_guard = state.lock().await;
        let registry = &state_guard.model_registry;
        let all_models = registry.get_models();

        let candidate = model.as_deref().filter(|m| !m.trim().is_empty() && *m != "default");
        
        if let Some(m_name) = candidate {
            if let Some(info) = registry.get_model(m_name) {
                (info.id.clone(), info.provider)
            } else if let Some(ref p_str) = provider {
                let p_id = crate::providers::ProviderId::from_str(p_str)
                    .unwrap_or(crate::providers::ProviderId::Ollama);
                (m_name.to_string(), p_id)
            } else if let Some(info) = all_models.iter().find(|info| info.id == m_name) {
                (info.id.clone(), info.provider)
            } else if let Some(best) = select_best_detected_model(&all_models) {
                (best.id.clone(), best.provider)
            } else {
                (m_name.to_string(), crate::providers::ProviderId::Ollama)
            }
        } else {
            // No model passed or "default" - dynamically pick best detected model from registry
            if let Some(best) = select_best_detected_model(&all_models) {
                (best.id.clone(), best.provider)
            } else if let Some(first) = all_models.first() {
                (first.id.clone(), first.provider)
            } else {
                return Err("No AI model available. Please make sure Ollama is running or configure an API provider in Settings.".to_string());
            }
        }
    };

    println!("[CHAR_AI] Generating persona using model '{}' ({:?}) for prompt: '{}'", model_to_use, provider_id, prompt.trim());

    let system_instructions = "You are an elite Character & Persona Designer for Megnix AI.\n\
The user will provide a brief concept, idea, or theme for a character/persona card.\n\
Your job is to autonomously invent and return a complete, deeply immersive persona as a STRICT JSON object.\n\
CRITICAL RULES:\n\
1. Output JSON ONLY. Do NOT output any <think> tags, thoughts, explanations, markdown commentary, or notes.\n\
2. You MUST write ALL sections thoroughly with high creative quality. Never leave any field blank or generic:\n\
   - \"name\": Full memorable Character Name\n\
   - \"description\": Punchy 1-2 sentence tagline / hook\n\
   - \"system_prompt\": Comprehensive system instructions covering background, lore, psychological depth, quirks, constraints, speaking rhythm, vocabulary, boundaries, and relationship to the user. Never break character.\n\
   - \"greeting\": Vivid, cinematic opening scene message when the user first enters the room. Include atmospheric actions in asterisks and spoken dialogue in quotes.\n\
   - \"tags\": Array of exactly 4 to 6 specific genre/personality tropes as strings\n\
   - \"category_id\": Integer between 1 and 50 representing the persona domain\n\
   - \"verbosity\": Float between 0.2 and 1.0 (recommended 0.75)\n\
   - \"creativity\": Float between 0.2 and 1.0 (recommended 0.85)\n\
   - \"humor\": Float between 0.0 and 1.0\n\
   - \"emoji\": A single representative emoji character (e.g. 🕵️, 🧙, ⚔️)\n\
Ensure every single section is fully populated.";

    let messages = vec![
        crate::backend::Message {
            role: "system".to_string(),
            content: system_instructions.to_string(),
            images: None,
        },
        crate::backend::Message {
            role: "user".to_string(),
            content: format!("Create an immersive persona based on this concept: \"{}\"", prompt.trim()),
            images: None,
        },
    ];

    let client = reqwest::Client::new();
    let mut stream = crate::multi_send::send_with_provider(
        client,
        model_to_use,
        provider_id,
        messages,
    );

    let mut full_response = String::new();
    use futures::StreamExt;
    while let Some(chunk) = stream.next().await {
        if let Ok(text) = chunk {
            if text
                .strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX)
                .is_some()
            {
                continue;
            }
            full_response.push_str(&text);
        }
    }

    if full_response.trim().is_empty() {
        return Err("AI returned an empty response. Please verify model connectivity.".to_string());
    }

    // Strip thinking blocks (<think>...</think> and <thought>...</thought>) completely
    let response_without_thinking = strip_thinking_blocks(&full_response);
    let trimmed = response_without_thinking.trim();

    // Check if provider returned an API error (e.g. {"error": "..."})
    if let Some(err_start) = trimmed.find('{') {
        if let Some(err_end) = trimmed.rfind('}') {
            let potential_json = &trimmed[err_start..=err_end];
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(potential_json) {
                if let Some(err) = val.get("error") {
                    let msg = if let Some(s) = err.as_str() {
                        s.to_string()
                    } else {
                        err.to_string()
                    };
                    return Err(format!("AI Model Provider Error: {}", msg));
                }
            }
        }
    }

    // Strip markdown code fences if wrapped in ```json ... ``` or ``` ... ```
    let cleaned = if let Some(stripped) = trimmed.strip_prefix("```json") {
        stripped
    } else if let Some(stripped) = trimmed.strip_prefix("```") {
        stripped
    } else {
        trimmed
    };
    let cleaned = cleaned.strip_suffix("```").unwrap_or(cleaned).trim();

    let start = cleaned.find('{').ok_or_else(|| format!("Could not find JSON in AI response: {}", cleaned))?;
    let end = cleaned.rfind('}').ok_or_else(|| format!("Could not find JSON close in AI response: {}", cleaned))?;
    let json_str = &cleaned[start..=end];

    let mut persona: GeneratedPersona = serde_json::from_str(json_str)
        .map_err(|e| format!("Failed to parse generated persona JSON: {}. Response was: {}", e, json_str))?;

    // Sanitize all text fields to ensure zero leaked thinking tags exist in the card data
    persona.name = sanitize_persona_field(&persona.name);
    persona.description = sanitize_persona_field(&persona.description);
    persona.system_prompt = sanitize_persona_field(&persona.system_prompt);
    persona.greeting = sanitize_persona_field(&persona.greeting);
    persona.tags = persona
        .tags
        .into_iter()
        .map(|t| sanitize_persona_field(&t))
        .filter(|t| !t.is_empty())
        .collect();

    // Fallbacks if any text field was left empty
    if persona.name.is_empty() {
        persona.name = "Unknown Persona".to_string();
    }
    if persona.description.is_empty() {
        persona.description = prompt.trim().to_string();
    }
    if persona.system_prompt.is_empty() {
        persona.system_prompt = format!("You are {}. Stay in character at all times.", persona.name);
    }
    if persona.greeting.is_empty() {
        persona.greeting = format!("*{} looks at you attentively.* 'Hello there.'", persona.name);
    }

    Ok(persona)
}
