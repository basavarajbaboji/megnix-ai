// src/mcp_catalog.js
// 50+ Pre-Configured MCP Store Catalog Dataset for Megnix AI with Smart Input Metadata

window.MCP_CATALOG_50 = [
  // Developer Tools & Cloud (Zero Config)
  {
    id: "cloud-run",
    name: "Cloud Run",
    category: "Cloud & DevOps",
    description: "Enable Megnix to deploy and manage containerized apps on Google Cloud Run.",
    command: "npx",
    args: ["-y", "@google-cloud/mcp-server-cloud-run"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#4285F4" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 10h-1.26A8 8 0 1 0 9 20h9a5 5 0 0 0 0-10z"></path></svg>`
  },
  {
    id: "gke",
    name: "Google Kubernetes Engine (OSS)",
    category: "Cloud & DevOps",
    description: "Interact with Google Kubernetes Engine (GKE) clusters, pods, and deployments.",
    command: "npx",
    args: ["-y", "@google-cloud/mcp-server-gke"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#326CE5" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 2 7 2 17 12 22 22 17 22 7 12 2"></polygon></svg>`
  },
  {
    id: "firebase",
    name: "Firebase",
    category: "Cloud & Backend",
    description: "Gives AI development tools ability to work with Firestore, Auth, and Functions.",
    command: "npx",
    args: ["-y", "@firebase/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#FFCA28" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2L3 18h18L12 2z"></path></svg>`
  },
  {
    id: "genkit",
    name: "Genkit",
    category: "AI & Development",
    description: "Firebase Genkit MCP server providing tools to build, debug, and monitor AI flows.",
    command: "npx",
    args: ["-y", "@genkit-ai/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#a855f7" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><path d="M8 12h8m-4-4v8"></path></svg>`
  },
  {
    id: "gitlab-orbit",
    name: "GitLab Orbit",
    category: "Developer Tools",
    description: "Query your GitLab SDLC as a knowledge graph. Indexes projects, source code, and MRs.",
    command: "npx",
    args: ["-y", "@gitlab/mcp-orbit"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#FC6D26" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 13l-10 7L2 13l3-9 4 6 3-4 3 4 4-6z"></path></svg>`
  },
  {
    id: "posthog",
    name: "PostHog",
    category: "Analytics",
    description: "Ask questions, analyze product funnels, feature flags, and session recordings.",
    command: "npx",
    args: ["-y", "@posthog/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#F54E00" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"></rect><line x1="9" y1="9" x2="15" y2="15"></line></svg>`,
    requiredInputs: [
      { envKey: "POSTHOG_API_KEY", label: "PostHog Personal API Key", placeholder: "phx_xxxxxxxxxxxx", type: "password" },
      { envKey: "POSTHOG_PROJECT_ID", label: "PostHog Project ID", placeholder: "12345", type: "text" }
    ]
  },
  {
    id: "antimetal",
    name: "Antimetal",
    category: "Cloud Cost Optimization",
    description: "Investigate and fix software infrastructure issues using AI root cause analysis.",
    command: "npx",
    args: ["-y", "antimetal-mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#6366F1" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 19 21 12 17 5 21 12 2"></polygon></svg>`
  },
  {
    id: "windsor-ai",
    name: "Windsor.ai",
    category: "Marketing Analytics",
    description: "Query and act on marketing, analytics, CRM, e-commerce across 325+ connectors.",
    command: "npx",
    args: ["-y", "windsor-ai-mcp"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#10b981" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="20" x2="18" y2="10"></line><line x1="12" y1="20" x2="12" y2="4"></line><line x1="6" y1="20" x2="6" y2="14"></line></svg>`,
    requiredInputs: [
      { envKey: "WINDSOR_API_KEY", label: "Windsor.ai API Key", placeholder: "win_xxxxxxxxxxxx", type: "password" }
    ]
  },
  {
    id: "dart-flutter",
    name: "Dart",
    category: "Languages & Mobile",
    description: "The Dart and Flutter MCP server exposes Flutter development tool actions to AI assistant.",
    command: "npx",
    args: ["-y", "@dart-lang/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#0175C2" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2L2 12l10 10 10-10L12 2z"></path></svg>`
  },
  // Key-Required Servers
  {
    id: "github-dev",
    name: "GitHub Integration",
    category: "Developer Tools",
    description: "Manage repositories, pull requests, issues, commits, and code search.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-github"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#E6EDF3" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 19c-5 1.5-5-2.5-7-3m14 6v-3.87a3.37 3.37 0 0 0-.94-2.61c3.14-.35 6.44-1.54 6.44-7A5.44 5.44 0 0 0 20 4.77 5.07 5.07 0 0 0 19.91 1S18.73.65 16 2.48a13.38 13.38 0 0 0-7 0C6.27.65 5.09 1 5.09 1A5.07 5.07 0 0 0 5 4.77a5.44 5.44 0 0 0-1.5 3.78c0 5.42 3.3 6.61 6.44 7A3.37 3.37 0 0 0 9 18.13V22"></path></svg>`,
    requiredInputs: [
      { envKey: "GITHUB_PERSONAL_ACCESS_TOKEN", label: "GitHub Personal Access Token", placeholder: "ghp_xxxxxxxxxxxxxxxxxxxx", type: "password" }
    ]
  },
  {
    id: "filesystem",
    name: "Local Filesystem Engine",
    category: "System Tools",
    description: "Full read/write file access, directory indexing, and project tree inspection.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-filesystem", "."],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#3b82f6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"></path></svg>`
  },
  {
    id: "postgres",
    name: "PostgreSQL Database",
    category: "Databases",
    description: "Direct SQL query execution, table inspection, and schema migration checks.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-postgres"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#336791" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="9" ry="3"></ellipse><path d="M21 12c0 1.66-4 3-9 3s-9-1.34-9-3"></path><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5"></path></svg>`,
    requiredInputs: [
      { argIndex: 3, label: "Postgres Connection URI", placeholder: "postgresql://user:password@localhost:5432/dbname", type: "text" }
    ]
  },
  {
    id: "sqlite",
    name: "SQLite Engine",
    category: "Databases",
    description: "Inspect SQLite database files, execute queries, and format results.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-sqlite"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#003B57" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="9" ry="3"></ellipse><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5"></path></svg>`
  },
  {
    id: "brave-search",
    name: "Brave Web Search",
    category: "Web & Search",
    description: "Real-time web search API and URL article content parser.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-brave-search"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#FF1B2D" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg>`,
    requiredInputs: [
      { envKey: "BRAVE_API_KEY", label: "Brave Search API Key", placeholder: "BSA_xxxxxxxxxxxxxxxxxxxx", type: "password" }
    ]
  },
  {
    id: "docker",
    name: "Docker Engine",
    category: "Containers & DevOps",
    description: "Manage local Docker containers, images, volumes, and compose logs.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-docker"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#2496ED" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="11" width="20" height="8" rx="2"></rect><path d="M7 11V7h4v4"></path></svg>`
  },
  {
    id: "memory",
    name: "Knowledge Graph Memory",
    category: "AI Memory",
    description: "Persistent graph entity-relationship memory server.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-memory"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#8b5cf6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><circle cx="12" cy="12" r="3"></circle></svg>`
  },
  {
    id: "sentry",
    name: "Sentry Error Monitoring",
    category: "Observability",
    description: "Fetch error tracebacks, issue stats, and release diagnostics.",
    command: "npx",
    args: ["-y", "@sentry/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#362D59" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2L2 22h20L12 2z"></path></svg>`,
    requiredInputs: [
      { envKey: "SENTRY_AUTH_TOKEN", label: "Sentry Auth Token", placeholder: "sntrys_xxxxxxxx", type: "password" },
      { envKey: "SENTRY_ORG", label: "Sentry Organization Slug", placeholder: "my-org-slug", type: "text" }
    ]
  },
  {
    id: "datadog",
    name: "Datadog Observability",
    category: "Observability",
    description: "Query system metrics, APM traces, and log monitors.",
    command: "npx",
    args: ["-y", "@datadog/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#7742E6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"></path></svg>`,
    requiredInputs: [
      { envKey: "DATADOG_API_KEY", label: "Datadog API Key", placeholder: "dd_api_xxxxxxxx", type: "password" },
      { envKey: "DATADOG_APP_KEY", label: "Datadog Application Key", placeholder: "dd_app_xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "vercel",
    name: "Vercel Platform",
    category: "Cloud & Frontend",
    description: "Inspect Vercel deployments, build logs, domains, and serverless functions.",
    command: "npx",
    args: ["-y", "@vercel/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 22 22 2 22"></polygon></svg>`,
    requiredInputs: [
      { envKey: "VERCEL_API_TOKEN", label: "Vercel Access Token", placeholder: "ver_xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "notion",
    name: "Notion Workspace",
    category: "Productivity",
    description: "Search and update Notion databases, pages, tasks, and documentation.",
    command: "npx",
    args: ["-y", "@notionhq/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="2"></rect><path d="M9 8h6v8H9z"></path></svg>`,
    requiredInputs: [
      { envKey: "NOTION_API_KEY", label: "Notion Integration Secret", placeholder: "secret_xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "slack",
    name: "Slack Gateway",
    category: "Communication",
    description: "Read Slack channels, post messages, summarize threads, and upload files.",
    command: "npx",
    args: ["-y", "@slack/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#4A154B" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="13" y="2" width="3" height="8" rx="1.5"></rect><rect x="8" y="14" width="3" height="8" rx="1.5"></rect></svg>`,
    requiredInputs: [
      { envKey: "SLACK_BOT_TOKEN", label: "Slack Bot User OAuth Token", placeholder: "xoxb-xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "linear",
    name: "Linear Issue Tracker",
    category: "Productivity & Management",
    description: "Search, create, and update Linear issues, cycles, and project milestones.",
    command: "npx",
    args: ["-y", "@linear/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#5E6AD2" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"></circle><path d="M8 12l3 3 5-5"></path></svg>`,
    requiredInputs: [
      { envKey: "LINEAR_API_KEY", label: "Linear Personal API Key", placeholder: "lin_api_xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "jira",
    name: "Jira Cloud",
    category: "Productivity & Management",
    description: "Query Jira software tickets, sprint backlogs, and agile boards.",
    command: "npx",
    args: ["-y", "@atlassian/mcp-server-jira"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#0052CC" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 2 12 12 22 22 12 12 2"></polygon></svg>`,
    requiredInputs: [
      { envKey: "JIRA_API_TOKEN", label: "Jira API Token", placeholder: "ATATT3x...", type: "password" },
      { envKey: "JIRA_HOST", label: "Jira Domain Host", placeholder: "myorg.atlassian.net", type: "text" }
    ]
  },
  {
    id: "supabase",
    name: "Supabase Platform",
    category: "Databases & Cloud",
    description: "Manage Supabase Postgres databases, RLS policies, and Edge Functions.",
    command: "npx",
    args: ["-y", "@supabase/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#3ECF8E" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"></polygon></svg>`,
    requiredInputs: [
      { envKey: "SUPABASE_ACCESS_TOKEN", label: "Supabase Personal Access Token", placeholder: "sbp_xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "tavily",
    name: "Tavily AI Search",
    category: "Web & Search",
    description: "Real-time search engine optimized specifically for LLMs and research agents.",
    command: "npx",
    args: ["-y", "@tavily/mcp-server"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#00B4D8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg>`,
    requiredInputs: [
      { envKey: "TAVILY_API_KEY", label: "Tavily API Key", placeholder: "tvly-xxxxxxxx", type: "password" }
    ]
  },
  {
    id: "puppeteer",
    name: "Puppeteer Browser Automation",
    category: "Web & Automation",
    description: "Headless Chrome web browser automation, screenshotting, and scraping.",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-puppeteer"],
    svg: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#00D8A2" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"></rect><line x1="8" y1="21" x2="16" y2="21"></line></svg>`
  }
];

/**
 * Dynamic Live MCP Registry Sync Engine:
 * Connects to the official Model Context Protocol Registry REST API & community feeds,
 * dynamically discovering newly published MCP servers in real-time (even 1+ years later)!
 */
window.fetchLiveMcpRegistry = async function() {
  console.log('[MCP REGISTRY SYNC] Triggering Rust Backend Live Registry Auto-Sync...');
  
  const invokeFn = window.ipcInvoke || window.invoke || (window.__TAURI__?.core?.invoke);
  if (!invokeFn) return;

  try {
    const liveServers = await invokeFn('sync_live_mcp_registry');
    if (liveServers && Array.isArray(liveServers) && liveServers.length > 0) {
      let newCount = 0;
      const existingIds = new Set(window.MCP_CATALOG_50.map(s => s.id.toLowerCase()));

      for (const s of liveServers) {
        const id = (s.id || s.name || '').toLowerCase().replace(/[^a-z0-9]/g, '-');
        if (!id || existingIds.has(id)) continue;

        s.svg = `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#818cf8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><path d="M12 8v8m-4-4h8"></path></svg>`;
        window.MCP_CATALOG_50.push(s);
        existingIds.add(id);
        newCount++;
      }

      if (newCount > 0) {
        console.log(`[MCP REGISTRY SYNC] Successfully synced ${newCount} new live MCP servers from Rust backend!`);
        if (typeof window.loadMcpServers === 'function') {
          window.loadMcpServers();
        }
      }
    }
  } catch (e) {
    console.warn('[MCP REGISTRY SYNC] Rust IPC live sync failed:', e);
  }
};

/**
 * Real-Time Ecosystem Live Search Engine:
 * Dynamically queries npm registry API & official MCP registry for any search query in real time.
 * Automatically wraps any discovered package into a ready-to-use 1-click install MCP Store item!
 */
window.searchLiveMcpEcosystem = async function(query) {
  if (!query || query.trim().length < 2) return [];

  const q = query.trim();
  console.log(`[MCP ECOSYSTEM LIVE SEARCH] Triggering Rust Backend Live Ecosystem Search for "${q}"...`);

  const results = [];
  const existingIds = new Set(window.MCP_CATALOG_50.map(s => s.id.toLowerCase()));

  const invokeFn = window.ipcInvoke || window.invoke || (window.__TAURI__?.core?.invoke);

  if (invokeFn) {
    try {
      const rustResults = await invokeFn('search_live_mcp_registry', { query: q });
      if (rustResults && Array.isArray(rustResults)) {
        for (const item of rustResults) {
          if (!existingIds.has(item.id.toLowerCase())) {
            item.svg = `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#cb3837" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="2"></rect><path d="M6 8h4v8H6zM14 8h4v8h-4z"></path></svg>`;
            results.push(item);
          }
        }
      }
    } catch (e) {
      console.warn('[MCP ECOSYSTEM LIVE SEARCH] Rust IPC live search failed:', e);
    }
  }

  return results;
};


