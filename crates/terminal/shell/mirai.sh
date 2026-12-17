# Mirai shell integration for Git Bash. Mirai starts bash with this file in place of the usual startup files,
# so it first reads them the way a login shell would, then wraps the prompt so each prompt also prints a few
# invisible marks: the last command's exit code, the current folder, and where the prompt starts and ends.

if [ -r /etc/profile ]; then . /etc/profile; fi
for __mirai_file in ~/.bash_profile ~/.bash_login ~/.profile; do
    if [ -r "$__mirai_file" ]; then . "$__mirai_file"; break; fi
done
unset __mirai_file

if [ -z "$__MIRAI_SHELL" ]; then
    __MIRAI_SHELL=1
    __mirai_history=""
    __mirai_ps1=""

    __mirai_start() {
        local code=$?
        if [ -n "$__mirai_history" ] && [ "$HISTCMD" != "$__mirai_history" ]; then
            builtin printf '\e]633;D;%s\a' "$code"
        fi
        __mirai_history=$HISTCMD
        builtin printf '\e]633;P;Cwd=%s\a' "$PWD"
        return $code
    }

    __mirai_end() {
        local code=$?
        if [[ "$PS1" != *'633;A'* ]]; then __mirai_ps1=$PS1; fi
        PS1="\[\e]633;A\a\]${__mirai_ps1}\[\e]633;B\a\]"
        return $code
    }

    PROMPT_COMMAND="__mirai_start${PROMPT_COMMAND:+; $PROMPT_COMMAND}; __mirai_end"
fi
