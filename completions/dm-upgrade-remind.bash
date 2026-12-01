_dm_upgrade_remind() {
    local current=${COMP_WORDS[COMP_CWORD]} previous= candidate
    COMPREPLY=()
    if (( COMP_CWORD > 0 )); then
        previous=${COMP_WORDS[COMP_CWORD-1]}
    fi
    case "$previous" in
        --low-version|--high-version)
            while IFS= read -r candidate; do
                [[ $candidate == "$current"* ]] && COMPREPLY+=("$candidate")
            done < <("${COMP_WORDS[0]}" --list-versions)
            ;;
        --instance|--output|--config|--log-file)
            while IFS= read -r candidate; do
                COMPREPLY+=("$candidate")
            done < <(compgen -f -- "$current")
            ;;
        --record-version) ;;
        --log-level) COMPREPLY=( $(compgen -W 'error info debug' -- "$current") ) ;;
        --completions) COMPREPLY=( $(compgen -W 'bash zsh' -- "$current") ) ;;
        *) COMPREPLY=( $(compgen -W '--low-version --high-version --instance --output --config --log-file --log-level --list-versions --record-version --list-known-versions --install-data --dameng-plugin-info --completions --help --version -h -V' -- "$current") ) ;;
    esac
    return 0
}
complete -o filenames -F _dm_upgrade_remind dm-upgrade-remind
