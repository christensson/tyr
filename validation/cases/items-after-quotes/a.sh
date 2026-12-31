x="$(echo "it's")" y=it\'s
# <tyr-item id="00000001-0000-4000-8000-0000000000e1" type="req">
# After a string in a command, and an apostrophe
# </tyr-item>
cat <<"A B" <<\C
it's
A B
# <tyr-item id="made-up" type="req">
C
# <tyr-item id="00000002-0000-4000-8000-0000000000e1" type="req">
# After two here-documents
# </tyr-item>
z="$(
  ls # it's
)" w=$'it\'s'
# <tyr-item id="00000003-0000-4000-8000-0000000000e1" type="req">
# After a comment in a command, and escapes
# </tyr-item>
key="$(trim "${1%%=*}" ${line%% #*})"
# <tyr-item id="0000000e-0000-4000-8000-0000000000e1" type="req">
# After a hash in a value
# </tyr-item>
main "$@"
