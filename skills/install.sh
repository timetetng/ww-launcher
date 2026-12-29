#!/usr/bin/env bash
set -euo pipefail

SKILL_NAME="ww-launcher"
REPO_SLUG="${WW_LAUNCHER_REPO:-timetetng/ww-launcher}"
RAW_REF="${WW_LAUNCHER_SKILL_REF:-main}"
RAW_URL="https://raw.githubusercontent.com/${REPO_SLUG}/${RAW_REF}/skills/${SKILL_NAME}/SKILL.md"
ALL_AGENTS=(universal claude-code opencode pi hermes-agent gemini-cli openclaw continue kiro-cli kode trae trae-cn codebuddy)

usage() {
  cat <<'EOF'
Install the ww-launcher agent skill into one or more agent skill directories.

Usage:
  skills/install.sh [options]

Options:
  --agent NAME    Install for a named agent (repeatable).
                  Known names: universal, claude-code, opencode, pi,
                  hermes-agent, gemini-cli, openclaw, continue, kiro-cli,
                  kode, trae, trae-cn, codebuddy, and shared-name aliases
                  codex, cursor, amp, cline, github-copilot, qwen-code,
                  roo, windsurf, goose, crush, droid, openhands, warp.
  --dir PATH      Install into PATH/ww-launcher (repeatable).
  --all           Install for every supported agent directory.
  --project       Use project-level paths in the current directory.
  --link          Symlink the skill directory instead of copying (local checkout only).
  --copy          Copy skill files (default).
  --uninstall     Remove installed ww-launcher skill from selected targets.
  --list          Show supported agents and their install paths.
  -h, --help      Show this help.

With no --agent/--dir/--all, existing agent directories are detected in
$HOME (or the current project with --project); if none are found, the
universal ~/.agents/skills directory is used.

Examples:
  skills/install.sh
  skills/install.sh --agent claude-code --agent opencode
  skills/install.sh --project --agent cursor
  skills/install.sh --dir ~/.agents/skills --copy
EOF
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 2
}

agent_key() {
  case "$1" in
    claude|claude-code) echo "claude-code" ;;
    hermes|hermes-agent) echo "hermes-agent" ;;
    kiro|kiro-cli) echo "kiro-cli" ;;
    gemini|gemini-cli) echo "gemini-cli" ;;
    universal|codex|cursor|amp|cline|github-copilot|qwen-code|roo|windsurf|goose|crush|droid|openhands|warp|opencode|pi|openclaw|continue|kode|trae|trae-cn|codebuddy) echo "$1" ;;
    *) return 1 ;;
  esac
}

agent_dir_for() {
  local key="$1" project="$2"
  case "$key" in
    universal|codex|cursor|amp|cline|github-copilot|qwen-code|roo|windsurf|goose|crush|droid|openhands|warp)
      if [ "$project" = 1 ]; then echo ".agents/skills"; else echo "$HOME/.agents/skills"; fi ;;
    claude-code)
      if [ "$project" = 1 ]; then echo ".claude/skills"; else echo "$HOME/.claude/skills"; fi ;;
    opencode)
      if [ "$project" = 1 ]; then echo ".opencode/skills"; else echo "$HOME/.config/opencode/skills"; fi ;;
    pi)
      if [ "$project" = 1 ]; then echo ".pi/skills"; else echo "$HOME/.pi/agent/skills"; fi ;;
    hermes-agent)
      if [ "$project" = 1 ]; then echo ".agents/skills"; else echo "$HOME/.hermes/skills"; fi ;;
    gemini-cli)
      if [ "$project" = 1 ]; then echo ".agents/skills"; else echo "$HOME/.gemini/skills"; fi ;;
    openclaw)
      if [ "$project" = 1 ]; then echo ".agents/skills"; else echo "$HOME/.openclaw/skills"; fi ;;
    continue)
      if [ "$project" = 1 ]; then echo ".continue/skills"; else echo "$HOME/.continue/skills"; fi ;;
    kiro-cli)
      if [ "$project" = 1 ]; then echo ".kiro/skills"; else echo "$HOME/.kiro/skills"; fi ;;
    kode)
      if [ "$project" = 1 ]; then echo ".kode/skills"; else echo "$HOME/.kode/skills"; fi ;;
    trae)
      if [ "$project" = 1 ]; then echo ".trae/skills"; else echo "$HOME/.trae/skills"; fi ;;
    trae-cn)
      if [ "$project" = 1 ]; then echo ".trae/skills"; else echo "$HOME/.trae-cn/skills"; fi ;;
    codebuddy)
      if [ "$project" = 1 ]; then echo ".codebuddy/skills"; else echo "$HOME/.codebuddy/skills"; fi ;;
    *) return 1 ;;
  esac
}

declare -a requested_agents=()
declare -a requested_dirs=()
project_mode=0
link_mode=0
do_uninstall=0
do_all=0
list_agents=0

while [ $# -gt 0 ]; do
  case "$1" in
    --agent)
      [ $# -ge 2 ] || die "--agent requires a name"
      requested_agents+=("$2")
      shift 2
      ;;
    --agent=*)
      requested_agents+=("${1#*=}")
      shift
      ;;
    --dir)
      [ $# -ge 2 ] || die "--dir requires a path"
      requested_dirs+=("$2")
      shift 2
      ;;
    --dir=*)
      requested_dirs+=("${1#*=}")
      shift
      ;;
    --all)
      do_all=1
      shift
      ;;
    --project)
      project_mode=1
      shift
      ;;
    --link)
      link_mode=1
      shift
      ;;
    --copy)
      link_mode=0
      shift
      ;;
    --uninstall)
      do_uninstall=1
      shift
      ;;
    --list)
      list_agents=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "unknown option: $1 (try --help)"
      ;;
  esac
done

if [ "$list_agents" = 1 ]; then
  printf '%-24s %-40s %s\n' "AGENT" "USER PATH" "PROJECT PATH"
  for agent in "${ALL_AGENTS[@]}"; do
    printf '%-24s %-40s %s\n' "$agent" "$(agent_dir_for "$agent" 0)" "$(agent_dir_for "$agent" 1)"
  done
  printf '\nShared-name aliases for universal: codex cursor amp cline github-copilot qwen-code roo windsurf goose crush droid openhands warp\n'
  exit 0
fi

declare -a target_dirs=()
declare -A seen_dirs=()

add_target_dir() {
  local dir="$1"
  [ -n "$dir" ] || die "empty target directory"
  if [ -z "${seen_dirs["$dir"]:-}" ]; then
    seen_dirs["$dir"]=1
    target_dirs+=("$dir")
  fi
}

# Explicit choices.
for agent in ${requested_agents[@]+"${requested_agents[@]}"}; do
  key="$(agent_key "$agent")" || die "unknown agent: $agent (try --list)"
  add_target_dir "$(agent_dir_for "$key" "$project_mode")"
done
for dir in ${requested_dirs[@]+"${requested_dirs[@]}"}; do
  add_target_dir "$dir"
done
if [ "$do_all" = 1 ]; then
  for key in "${ALL_AGENTS[@]}"; do
    add_target_dir "$(agent_dir_for "$key" "$project_mode")"
  done
fi

# Auto-detect existing agent installations.
if [ "${#target_dirs[@]}" -eq 0 ]; then
  if [ "$project_mode" = 1 ]; then
    [ -d ".claude" ] && add_target_dir ".claude/skills"
    [ -d ".opencode" ] && add_target_dir ".opencode/skills"
    [ -d ".pi" ] && add_target_dir ".pi/skills"
    [ -d ".gemini" ] && add_target_dir ".agents/skills"
    [ -d ".continue" ] && add_target_dir ".continue/skills"
    [ -d ".kiro" ] && add_target_dir ".kiro/skills"
    [ -d ".kode" ] && add_target_dir ".kode/skills"
    [ -d ".trae" ] && add_target_dir ".trae/skills"
    [ -d ".codebuddy" ] && add_target_dir ".codebuddy/skills"
    [ -d ".agents" ] && add_target_dir ".agents/skills"
    if [ "${#target_dirs[@]}" -eq 0 ]; then
      add_target_dir ".agents/skills"
    fi
  else
    if [ -d "$HOME/.claude" ] || command -v claude >/dev/null 2>&1; then add_target_dir "$HOME/.claude/skills"; fi
    if [ -d "$HOME/.config/opencode" ] || command -v opencode >/dev/null 2>&1; then add_target_dir "$HOME/.config/opencode/skills"; fi
    if [ -d "$HOME/.pi" ] || command -v pi >/dev/null 2>&1; then add_target_dir "$HOME/.pi/agent/skills"; fi
    if [ -d "$HOME/.hermes" ] || command -v hermes >/dev/null 2>&1; then add_target_dir "$HOME/.hermes/skills"; fi
    if [ -d "$HOME/.gemini" ] || command -v gemini >/dev/null 2>&1; then add_target_dir "$HOME/.gemini/skills"; fi
    if [ -d "$HOME/.openclaw" ]; then add_target_dir "$HOME/.openclaw/skills"; fi
    if [ -d "$HOME/.continue" ]; then add_target_dir "$HOME/.continue/skills"; fi
    if [ -d "$HOME/.kiro" ]; then add_target_dir "$HOME/.kiro/skills"; fi
    if [ -d "$HOME/.kode" ]; then add_target_dir "$HOME/.kode/skills"; fi
    if [ -d "$HOME/.trae" ]; then add_target_dir "$HOME/.trae/skills"; fi
    if [ -d "$HOME/.trae-cn" ]; then add_target_dir "$HOME/.trae-cn/skills"; fi
    if [ -d "$HOME/.codebuddy" ]; then add_target_dir "$HOME/.codebuddy/skills"; fi
    if [ -d "$HOME/.agents" ] || [ -d "$HOME/.codex" ] || [ -d "$HOME/.cursor" ] || \
       [ -d "$HOME/.config/agents" ] || [ -d "$HOME/.config/amp" ] || \
       command -v codex >/dev/null 2>&1 || command -v cursor >/dev/null 2>&1 || \
       command -v qwen >/dev/null 2>&1 || command -v amp >/dev/null 2>&1; then
      add_target_dir "$HOME/.agents/skills"
    fi
    if [ "${#target_dirs[@]}" -eq 0 ]; then
      add_target_dir "$HOME/.agents/skills"
    fi
  fi
fi

tmp_dir=""
cleanup() {
  if [ -n "$tmp_dir" ]; then
    rm -rf -- "$tmp_dir"
  fi
}
trap cleanup EXIT

skill_src=""
resolve_skill_source() {
  if [ -n "${WW_LAUNCHER_SKILL_SRC:-}" ]; then
    [ -f "${WW_LAUNCHER_SKILL_SRC}/SKILL.md" ] || die "WW_LAUNCHER_SKILL_SRC has no SKILL.md: $WW_LAUNCHER_SKILL_SRC"
    skill_src="${WW_LAUNCHER_SKILL_SRC%/}"
    return
  fi

  local script_path="${BASH_SOURCE[0]:-}" script_dir=""
  if [ -n "$script_path" ] && [ -f "$script_path" ]; then
    script_dir="$(CDPATH= cd -- "$(dirname -- "$script_path")" && pwd)"
  fi
  if [ -n "$script_dir" ] && [ -f "$script_dir/$SKILL_NAME/SKILL.md" ]; then
    skill_src="$script_dir/$SKILL_NAME"
    return
  fi
  if [ -n "$script_dir" ] && [ -f "$script_dir/skills/$SKILL_NAME/SKILL.md" ]; then
    skill_src="$script_dir/skills/$SKILL_NAME"
    return
  fi
  if [ -n "$script_dir" ] && [ -f "$script_dir/SKILL.md" ]; then
    skill_src="$script_dir"
    return
  fi

  [ "$link_mode" = 0 ] || die "--link requires running from a local repository checkout"
  command -v curl >/dev/null 2>&1 || die "curl is required when not running from a local checkout"
  tmp_dir="$(mktemp -d)"
  mkdir -p "$tmp_dir/$SKILL_NAME"
  curl -fsSL "$RAW_URL" -o "$tmp_dir/$SKILL_NAME/SKILL.md" || die "failed to download $RAW_URL"
  skill_src="$tmp_dir/$SKILL_NAME"
}

if [ "$do_uninstall" = 0 ]; then
  resolve_skill_source
fi

for skills_dir in "${target_dirs[@]}"; do
  dest="$skills_dir/$SKILL_NAME"
  if [ "$do_uninstall" = 1 ]; then
    if [ -e "$dest" ] || [ -L "$dest" ]; then
      rm -rf -- "$dest"
      printf 'removed %s\n' "$dest"
    else
      printf 'not installed: %s\n' "$dest"
    fi
    continue
  fi

  mkdir -p -- "$skills_dir"
  rm -rf -- "$dest"
  if [ "$link_mode" = 1 ]; then
    ln -s -- "$skill_src" "$dest"
    printf 'linked %s -> %s\n' "$dest" "$skill_src"
  else
    mkdir -p -- "$dest"
    cp -R -- "$skill_src/." "$dest/"
    printf 'installed %s\n' "$dest"
  fi
done
