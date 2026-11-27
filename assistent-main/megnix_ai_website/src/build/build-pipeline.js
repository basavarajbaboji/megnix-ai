import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';
import { SITE } from '../config/site.js';

// Resolve directory paths in ES module scope
const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const rootDir = path.resolve(__dirname, '../../');
const contentDir = path.resolve(rootDir, 'content/en');
const publicDir = path.resolve(rootDir, 'public');

// Ensure public directory exists
if (!fs.existsSync(publicDir)) {
  fs.mkdirSync(publicDir, { recursive: true });
}

// Copy content directory to public/content for static serving
const srcContent = path.resolve(rootDir, 'content');
const destContent = path.resolve(publicDir, 'content');
try {
  if (fs.existsSync(destContent)) {
    fs.rmSync(destContent, { recursive: true, force: true });
  }
  copyDirRecursive(srcContent, destContent);
  console.log('Megnix Build Pipeline: Copied content folder to public/content successfully.');
} catch (err) {
  console.error('Megnix Build Pipeline: Failed to copy content folder!', err);
}

function copyDirRecursive(src, dest) {
  if (!fs.existsSync(src)) return;
  fs.mkdirSync(dest, { recursive: true });
  const entries = fs.readdirSync(src, { withFileTypes: true });
  for (let entry of entries) {
    const srcPath = path.join(src, entry.name);
    const destPath = path.join(dest, entry.name);
    if (entry.isDirectory()) {
      copyDirRecursive(srcPath, destPath);
    } else {
      fs.copyFileSync(srcPath, destPath);
    }
  }
}

console.log('Megnix Build Pipeline: Running pre-build static generation...');

try {
  generateSearchIndex();
  generateSitemap();
  generateRssFeed();
  generateRobotsAndManifest();
  console.log('Megnix Build Pipeline: Successfully generated sitemap, RSS feed, search indexes, and manifest vectors.');
} catch (err) {
  console.error('Megnix Build Pipeline: Execution failed!', err);
  process.exit(1);
}

/* --- 1. Search Index Generator (search-index.json) --- */
function generateSearchIndex() {
  const index = [];

  // Parse Docs folder
  const docsFolder = path.resolve(contentDir, 'docs');
  if (fs.existsSync(docsFolder)) {
    const files = fs.readdirSync(docsFolder).filter(f => f.endsWith('.html'));
    files.forEach(file => {
      const pageKey = file.replace('.html', '');
      const content = fs.readFileSync(path.resolve(docsFolder, file), 'utf-8');
      const items = parseHtmlToSections(content, 'Documentation', `/docs/?page=${pageKey}`);
      index.push(...items);
    });
  }

  // Parse Legal folder
  const legalFolder = path.resolve(contentDir, 'legal');
  if (fs.existsSync(legalFolder)) {
    const files = fs.readdirSync(legalFolder).filter(f => f.endsWith('.html'));
    files.forEach(file => {
      const docKey = file.replace('.html', '');
      const content = fs.readFileSync(path.resolve(legalFolder, file), 'utf-8');
      const items = parseHtmlToSections(content, 'Legal Policy', `/legal/?doc=${docKey}`);
      index.push(...items);
    });
  }

  fs.writeFileSync(
    path.resolve(publicDir, 'search-index.json'),
    JSON.stringify(index, null, 2),
    'utf-8'
  );
  // Also write to root for dev accessibility
  fs.writeFileSync(
    path.resolve(rootDir, 'search-index.json'),
    JSON.stringify(index, null, 2),
    'utf-8'
  );
  console.log(`- Generated search index with ${index.length} indexes.`);
}

function parseHtmlToSections(html, category, baseUrl) {
  const sections = [];
  const lines = html.split('\n');
  
  let pageTitle = 'Untitled';
  let currentHeader = '';
  let contentBuffer = [];

  lines.forEach(line => {
    // Check for HTML headings
    const h1Match = line.match(/<h1[^>]*>(.*?)<\/h1>/i);
    const h2Match = line.match(/<h2[^>]*>(.*?)<\/h2>/i);
    const h3Match = line.match(/<h3[^>]*>(.*?)<\/h3>/i);

    if (h1Match) {
      pageTitle = cleanHtmlText(h1Match[1]);
      currentHeader = pageTitle;
    } else if (h2Match) {
      if (contentBuffer.length > 0) {
        sections.push(createIndexItem(pageTitle, currentHeader, contentBuffer.join(' '), category, baseUrl));
      }
      currentHeader = cleanHtmlText(h2Match[1]);
      contentBuffer = [];
    } else if (h3Match) {
      if (contentBuffer.length > 0) {
        sections.push(createIndexItem(pageTitle, currentHeader, contentBuffer.join(' '), category, baseUrl));
      }
      currentHeader = cleanHtmlText(h3Match[1]);
      contentBuffer = [];
    } else {
      const cleanLine = cleanHtmlText(line);
      if (cleanLine) {
        contentBuffer.push(cleanLine);
      }
    }
  });

  if (contentBuffer.length > 0) {
    sections.push(createIndexItem(pageTitle, currentHeader, contentBuffer.join(' '), category, baseUrl));
  }

  return sections;
}

function cleanHtmlText(htmlStr) {
  return htmlStr
    .replace(/<[^>]+>/g, '') // strip HTML tags
    .replace(/&nbsp;/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .trim();
}

function createIndexItem(pageTitle, header, contentText, category, baseUrl) {
  const snippet = contentText.slice(0, 120);
  const anchor = header.toLowerCase().replace(/[^a-z0-9]+/g, '-');
  const url = header === pageTitle ? baseUrl : `${baseUrl}#${anchor}`;

  return {
    title: header,
    category: category,
    url: url,
    content: contentText,
    snippet: snippet
  };
}

/* --- 2. Sitemap Generator (sitemap.xml) --- */
function generateSitemap() {
  const lastMod = new Date().toISOString().split('T')[0];
  const pages = [
    { loc: '', priority: '1.0' },
    { loc: 'docs/', priority: '0.8' },
    { loc: 'download/', priority: '0.8' },
    { loc: 'architecture/', priority: '0.7' },
    { loc: 'changelog/', priority: '0.6' },
    { loc: 'legal/', priority: '0.5' }
  ];

  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${pages.map(p => `  <url>
    <loc>${SITE.domain}/${p.loc}</loc>
    <lastmod>${lastMod}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>${p.priority}</priority>
  </url>`).join('\n')}
</urlset>`;

  fs.writeFileSync(path.resolve(publicDir, 'sitemap.xml'), xml, 'utf-8');
  console.log('- Generated sitemap.xml.');
}

/* --- 3. RSS / Release Feed Generator (feed.xml) --- */
function generateRssFeed() {
  const changelogPath = path.resolve(contentDir, 'changelog.json');
  if (!fs.existsSync(changelogPath)) {
    console.warn('- Skipped feed.xml: changelog.json not found.');
    return;
  }

  const changelogData = JSON.parse(fs.readFileSync(changelogPath, 'utf-8'));
  const latestItem = changelogData[0] || { date: new Date().toUTCString() };
  
  const pubDate = new Date(latestItem.date).toUTCString();

  const xml = `<?xml version="1.0" encoding="UTF-8" ?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">
<channel>
  <title>Megnix AI Release Feed</title>
  <link>${SITE.domain}/changelog/</link>
  <description>Stay updated on the latest Megnix AI software releases, new features, and security patches.</description>
  <lastBuildDate>${pubDate}</lastBuildDate>
  <pubDate>${pubDate}</pubDate>
  <atom:link href="${SITE.domain}/feed.xml" rel="self" type="application/rss+xml" />
  
  ${changelogData.map(item => `
  <item>
    <title>v${item.version} (Rev ${item.revision}) - ${item.title}</title>
    <link>${SITE.domain}/changelog/#v${item.version}</link>
    <guid>${SITE.domain}/changelog/#v${item.version}-rev${item.revision}</guid>
    <pubDate>${new Date(item.date).toUTCString()}</pubDate>
    <description><![CDATA[
      <h3>Release Highlights:</h3>
      ${item.features.length > 0 ? `<h4>New Features:</h4><ul>${item.features.map(f => `<li>${f}</li>`).join('')}</ul>` : ''}
      ${item.fixes.length > 0 ? `<h4>Fixes:</h4><ul>${item.fixes.map(f => `<li>${f}</li>`).join('')}</ul>` : ''}
      ${item.security.length > 0 ? `<h4>Security updates:</h4><ul>${item.security.map(s => `<li>${s}</li>`).join('')}</ul>` : ''}
      ${item.legal.length > 0 ? `<h4>Legal adjustments:</h4><ul>${item.legal.map(l => `<li>${l}</li>`).join('')}</ul>` : ''}
    ]]></description>
  </item>
  `).join('\n')}
</channel>
</rss>`;

  fs.writeFileSync(path.resolve(publicDir, 'feed.xml'), xml, 'utf-8');
  console.log('- Generated feed.xml (Release RSS feed).');
}

/* --- 4. robots.txt & Webmanifest --- */
function generateRobotsAndManifest() {
  const robots = `User-agent: *
Allow: /

Sitemap: ${SITE.domain}/sitemap.xml
`;

  const manifest = {
    name: "Megnix AI Workspace",
    short_name: "Megnix AI",
    description: "Your private, offline-first artificial intelligence workspace.",
    start_url: "/",
    display: "standalone",
    background_color: "#ffffff",
    theme_color: "#4E3CFF",
    icons: [
      {
        src: "/logo.svg",
        sizes: "any",
        type: "image/svg+xml"
      }
    ]
  };

  fs.writeFileSync(path.resolve(publicDir, 'robots.txt'), robots, 'utf-8');
  fs.writeFileSync(
    path.resolve(publicDir, 'manifest.webmanifest'),
    JSON.stringify(manifest, null, 2),
    'utf-8'
  );
  console.log('- Generated robots.txt & manifest.webmanifest.');
}
