_dm_database_upgrade_remind() {
    local current=${COMP_WORDS[COMP_CWORD]} previous= candidate
    local sub=${COMP_WORDS[1]-} mode=options
    local review='-c --config -i --instance -o --output --checklist --low-version --high-version --from --to --log-level --log-file'
    local choices="import add list compare diff verify help $review --list-versions --record-version --import-defaults --list-known-versions --install-data --dameng-plugin-info --completions --help --version -h -V"
    COMPREPLY=()
    if (( COMP_CWORD > 0 )); then
        previous=${COMP_WORDS[COMP_CWORD-1]}
    fi
    if (( COMP_CWORD > 1 )); then
        case "$sub" in
            compare)
                choices="$review --help -h"
                [[ $current == -* ]] || mode=versions ;;
            verify) choices="--checklist --from -o --output --help -h" ;;
            diff) choices="--before --after --exit-code -o --output --help -h" ;;
            import)
                choices='--bundle --source-counts --help -h'
                if [[ $current != -* ]]; then
                    mode=versions
                    local i
                    for ((i=2; i<COMP_CWORD; i++)); do
                        case ${COMP_WORDS[i]} in
                            --source-counts) ((i++)) ;;
                            --source-counts=*|--) ;;
                            *) mode=files ;;
                        esac
                    done
                fi ;;
            add) choices='--help -h'; [[ $current == -* ]] || mode=versions ;;
            list) choices='--details --help -h' ;;
            help) choices='import add list compare diff verify' ;;
        esac
    fi
    case "$previous" in
        --source-counts) return 0 ;;
        --low-version|--high-version|--to|--record-version|--import-defaults) mode=versions ;;
        -i|--instance|-o|--output|-c|--config|--log-file|--from|--bundle|--checklist|--before|--after) mode=files ;;
        --log-level) mode=options; choices='error info debug' ;;
        --completions) mode=options; choices='bash zsh' ;;
    esac
    if (( COMP_CWORD >= 2 )) && [[ ${COMP_WORDS[COMP_CWORD-2]} == --import-defaults ]]; then
        mode=files
    fi
    case "$mode" in
        versions)
            while IFS= read -r candidate; do
                [[ $candidate == "$current"* ]] && COMPREPLY+=("$candidate")
            done < <("${COMP_WORDS[0]}" --list-known-versions 2>/dev/null)
            ;;
        files)
            while IFS= read -r candidate; do
                COMPREPLY+=("$candidate")
            done < <(compgen -f -- "$current")
            ;;
        options)
            while IFS= read -r candidate; do
                COMPREPLY+=("$candidate")
            done < <(compgen -W "$choices" -- "$current")
            ;;
    esac
    return 0
}
complete -o filenames -F _dm_database_upgrade_remind dm-database-upgrade-remind
