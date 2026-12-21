import {EditorState} from "@codemirror/state";
import {EditorView, keymap, lineNumbers, highlightActiveLine, drawSelection} from "@codemirror/view";
import {defaultKeymap, indentWithTab} from "@codemirror/commands";
import {StreamLanguage, syntaxHighlighting, defaultHighlightStyle, bracketMatching, indentOnInput} from "@codemirror/language";
import {rust} from "@codemirror/lang-rust";
import {autocompletion} from "@codemirror/autocomplete";

const rui = StreamLanguage.define({
  token(stream) {
    if(stream.eatSpace()) return null;
    if(stream.match("//")) {stream.skipToEnd();return "comment";}
    if(stream.match(/"(?:\\.|[^"\\])*"?/)) return "string";
    if(stream.match(/\d+/)) return "number";
    if(stream.match(/[A-Za-z_][A-Za-z_0-9]*/)) {
      return /^[A-Z]/.test(stream.current()) ? "keyword" : "propertyName";
    }
    stream.next();return "punctuation";
  }
});

for(const field of ["rui","rust"]) {
  const area=document.getElementById(field), wrapper=area.parentElement;
  const host=document.createElement("div");host.className="cm-host";wrapper.after(host);
  let syncing=false;
  const complete=context=>{
    const word=context.matchBefore(/[A-Za-z_][A-Za-z_0-9]*/);
    if(!word||(!context.explicit&&word.from===word.to))return null;
    const options=window.ruiCompletions(context.state.doc.toString(),context.pos,field)
      .map(label=>({label,type:"keyword"}));
    return {from:word.from,options};
  };
  const view=new EditorView({
    parent:host,
    state:EditorState.create({
      doc:area.value,
      extensions:[
        lineNumbers(),highlightActiveLine(),drawSelection(),indentOnInput(),bracketMatching(),
        syntaxHighlighting(defaultHighlightStyle,{fallback:true}),field==="rui"?rui:rust(),
        autocompletion({override:[complete]}),
        keymap.of([
          {key:"Mod-z",run:()=>{document.getElementById("undo").click();return true;}},
          {key:"Mod-Shift-z",run:()=>{document.getElementById("redo").click();return true;}},
          ...defaultKeymap,indentWithTab
        ]),
        EditorView.contentAttributes.of({"aria-label":field==="rui"?"Разметка RUI":"Код Rust"}),
        EditorView.updateListener.of(update=>{
          if(syncing)return;
          if(update.docChanged) {
            area.value=update.state.doc.toString();
            const s=update.state.selection.main;area.setSelectionRange(s.from,s.to);
            area.dispatchEvent(new Event("input",{bubbles:true}));
          } else if(update.selectionSet) {
            const s=update.state.selection.main;area.setSelectionRange(s.from,s.to);
          }
        })
      ]
    })
  });
  area.addEventListener("rui-buffer-reset",()=>{
    const value=area.value;
    if(value===view.state.doc.toString())return;
    syncing=true;
    try {view.dispatch({changes:{from:0,to:view.state.doc.length,insert:value}});}
    finally {syncing=false;}
  });
  wrapper.hidden=true;
  host.addEventListener("focusin",()=>{const s=view.state.selection.main;area.setSelectionRange(s.from,s.to);});
}
