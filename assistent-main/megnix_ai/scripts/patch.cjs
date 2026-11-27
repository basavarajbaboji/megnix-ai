const fs = require('fs');
let code = fs.readFileSync('main.js', 'utf8');

const targetStr = `const result = await this.executeCommand(jobId, commandId, cmd, agency);

          combinedFeedback += \`Command: \${cmd.name}\\nResult status: \${result.reason || 'completed'}\\nExit code: \${result.exitCode}\\n\`;`;

const replacementStr = `const result = await this.executeCommand(jobId, commandId, cmd, agency);

          const failed = result.exitCode !== 0 || result.success === false || result.reason === 'failure' || result.reason === 'ROUTER_FAILURE';
          const status = failed ? 'failed' : 'completed';
          combinedFeedback += \`Command: \${cmd.name}\\nResult status: \${status}\\nExit code: \${result.exitCode}\\n\`;`;

code = code.replace(targetStr, replacementStr);

const cancelTarget = `if (result.exitCode !== 0 || result.reason === 'USER_CANCEL' || result.integrity === 'COMPROMISED') {`;
const cancelReplacement = `if (failed || result.reason === 'USER_CANCEL' || result.integrity === 'COMPROMISED') {`;

code = code.replace(cancelTarget, cancelReplacement);

// Fix download block 1
code = code.replace(
  /return result\.success \? \{ exitCode: 0 \} : \{ exitCode: 1, error: result\.error \};/g,
  "return result.success ? { exitCode: 0 } : { exitCode: 1, error: result.error, reason: 'failure', success: false };"
);

// Fix all return { exitCode: 1, error: ... }
code = code.replace(
  /exitCode: 1, error: (result\.error \|\| '[^']+')([ \n]*)\}/g,
  "exitCode: 1, error: $1, reason: 'failure', success: false }"
);

code = code.replace(
  /exitCode: 1, error: (e\.message \|\| '[^']+')([ \n]*)\}/g,
  "exitCode: 1, error: $1, reason: 'failure', success: false }"
);

code = code.replace(
  /exitCode: 1, error: 'No package name specified'([ \n]*)\}/g,
  "exitCode: 1, error: 'No package name specified', reason: 'failure', success: false }"
);

fs.writeFileSync('main.js', code);
console.log('main.js updated successfully');
