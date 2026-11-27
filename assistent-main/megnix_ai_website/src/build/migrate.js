import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';
import { marked } from 'marked';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const contentDir = path.resolve(__dirname, '../../content/en');

// Configure marked options
marked.setOptions({
  gfm: true,
  breaks: true
});

function migrateFolder(folderName) {
  const folderPath = path.resolve(contentDir, folderName);
  if (!fs.existsSync(folderPath)) {
    console.log(`Folder not found: ${folderPath}`);
    return;
  }

  const files = fs.readdirSync(folderPath);
  files.forEach(file => {
    if (file.endsWith('.md')) {
      const filePath = path.join(folderPath, file);
      const mdContent = fs.readFileSync(filePath, 'utf-8');
      
      // Convert markdown to html content
      const htmlContent = `<div class="markdown-body">\n${marked.parse(mdContent)}\n</div>`;
      
      const newFileName = file.replace('.md', '.html');
      const newFilePath = path.join(folderPath, newFileName);
      
      fs.writeFileSync(newFilePath, htmlContent, 'utf-8');
      fs.unlinkSync(filePath); // delete original md file
      console.log(`Migrated: ${file} -> ${newFileName}`);
    }
  });
}

console.log('Starting markdown to HTML migration...');
migrateFolder('docs');
migrateFolder('legal');
console.log('Migration finished successfully!');
