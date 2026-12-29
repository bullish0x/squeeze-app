// Shared by desktop, Android and the Hub browser client. No credentials enter this dialog.
(() => {
  let dialog, busy = false, timer, sequence = 0;
  const node = (parent, kind, text) => {
    const e = document.createElement(kind);
    if (text != null) e.textContent = text;
    parent.append(e);
    return e;
  };
  const label = x => (x.name ? "@" + x.name : "Juicer") + " #" + x.tag;
  const button = (parent, text, fn, primary=false) => {
    const e = node(parent, "button", text);
    e.type = "button";
    e.className = primary ? "go" : "";
    e.onclick = fn;
    return e;
  };
  const title = (text) => {
    dialog.replaceChildren();
    button(dialog, "Close", () => dialog.close()).style.float = "right";
    node(dialog,"h2",text);
  };
  const note = text => node(dialog,"p",text);
  const reload = () => run({action:"status"});
  async function run(data) {
    if (busy || !dialog?.open) return;
    const seq = ++sequence;
    busy = true;
    dialog.setAttribute("aria-busy","true");
    try {
      const result = await window.pairTransport(data);
      if (seq !== sequence || !dialog.open) return;
      if (result?.error || !result) throw Error();
      clearTimeout(timer);
      if (data.action === "status") show(result);
      else if (data.action === "issue") {
        title("Add a Juicer");
        note("Enter this code on your other juicer within five minutes. Keep it private.");
        node(dialog,"code",result.code);
        const more = node(dialog,"details");
        node(more,"summary","Show QR code");
        const canvas = node(more,"canvas");
        const size = result.qr.length;
        canvas.width = canvas.height = (size+8)*6;
        const ctx = canvas.getContext("2d");
        ctx.fillStyle = "white";
        ctx.fillRect(0,0,canvas.width,canvas.height);
        ctx.fillStyle = "black";
        result.qr.forEach((line,y) => Array.from(line).forEach((bit,x) => {
          if (bit==="1") ctx.fillRect((x+4)*6,(y+4)*6,6,6);
        }));
        node(more,"p","Scan with your phone’s camera and paste the text into My Crate.");
        button(dialog,"Check for request",reload,true);
        note("Check the device tag before approving. Closing this window hides the code.");
        timer=setTimeout(reload,300000);
      } else if (data.action === "preview") {
        title("Join this crate?");
        note("Share one leaderboard entry with "+label(result)+" ("+result.device+")? That name will appear on the board. Both devices keep their own history and can unlink.");
        button(dialog,"Request link",()=>run({action:"request",code:data.code,ref:result.ref}),true);
        button(dialog,"Back",reload);
      } else {
        busy=false;
        await reload();
      }
    } catch {
      if (seq !== sequence || !dialog.open) return;
      title("Check your pairing code");
      note("Couldn’t confirm this step. Check the code, connection and both devices. Codes expire after five minutes.");
      button(dialog,"Refresh",reload,true);
    } finally {
      if (seq===sequence) { busy=false; dialog.removeAttribute("aria-busy"); }
    }
  }
  function show(state) {
    title("My Crate");
    const summary=node(dialog,"section");
    summary.className="sq-total";
    node(summary,"strong",state.points.toLocaleString());
    node(summary,"span"," oranges");
    node(summary,"p",label(state)+" · "+state.crate);
    for (const d of state.devices) {
      const card=node(dialog,"div");
      node(card,"strong",d.device);
      if (d.self || d.primary) node(card,"small",d.self && d.primary ? "This Juicer · Primary" : d.self ? "This Juicer" : "Primary");
      node(card,"p",d.points.toLocaleString()+" oranges · "+d.jobs.toLocaleString()+" jobs");
      if (d.ref) button(card,"Unlink",()=>{
        title("Unlink "+d.device+"?");
        note("This device will keep its own points and history. Its contributions will leave the combined score.");
        button(dialog,"Unlink device",()=>run({action:"unlink",ref:d.ref}),true);
        button(dialog,"Back",reload);
      });
    }
    const p=state.pending;
    if (p) {
      timer=setTimeout(reload,Math.min(300000,Math.max(5000,p.expires*1000-Date.now())));
      note(p.canApprove ? "Link "+label(p)+" ("+p.device+") with "+p.points.toLocaleString()+" oranges? Only approve a device you recognize."
        : p.outgoing ? "Waiting for "+label(p)+" to approve." : "Waiting for your other device to enter the code.");
      if (p.canApprove) button(dialog,"Approve link",()=>run({action:"approve",ref:p.ref}),true);
      button(dialog,"Cancel request",()=>run({action:"cancel",ref:p.ref}));
    } else if (state.owner) {
      note("Add a Juicer to this crate. On the other device, join first and open My Crate.");
      button(dialog,"Create pairing code",()=>run({action:"issue"}),true);
      if (state.devices.length===1) {
        const field=node(dialog,"input");
        field.type="text";
        field.placeholder="SQZP-…";
        field.setAttribute("aria-label","Pairing code");
        field.autocomplete="off";
        field.spellcheck=false;
        field.maxLength=40;
        button(dialog,"Join a crate",()=>run({action:"preview",code:field.value.trim().toUpperCase()}));
      }
    } else note("Use the primary juicer to add another device or edit your shared name.");
    button(dialog,"Refresh",reload);
    note("The leaderboard can take a minute to refresh. Recovery moves one login and is separate from pairing.");
  }
  window.openPairing=()=>{
    if (dialog?.open) return;
    if (!dialog) {
      const style=node(document.head,"style");
      style.textContent=`
      dialog.sq-pair{box-sizing:border-box;background:#19191d;color:#fff;width:min(420px,94vw);max-height:88vh;padding:22px;border:1px solid #48484c;border-radius:22px;margin:auto;overflow:auto;font:16px/1.4 system-ui;text-align:left}
      dialog.sq-pair::backdrop{background:#000a}
      .sq-pair h2{font:bold 23px/1.25 system-ui;margin:6px 0 20px;color:white}
      .sq-pair p{font:15px/1.45 system-ui;color:#cccdd4;margin:10px 0}
      .sq-pair .sq-total{display:block;background:#28282c;border-radius:16px;padding:16px;margin:16px 0;color:#ff963b;border:0}
      .sq-pair .sq-total strong{font:800 34px/1 system-ui;letter-spacing:-1px}
      .sq-pair .sq-total p{margin:8px 0 0;font-size:14px}
      .sq-pair div{padding:14px 0;border-bottom:1px solid #414146;position:relative}
      .sq-pair div p{margin:4px 0}
      .sq-pair div small{display:block;font:600 13px system-ui;color:#ff963b;margin-top:4px}
      .sq-pair div button{position:absolute;top:10px;right:0;margin-right:0;font-size:13px}
      .sq-pair div strong{font:700 16px monospace;color:white}
      @media(max-width:360px){.sq-pair div button{position:static}}
      .sq-pair button,.sq-pair input{box-sizing:border-box;width:auto;min-height:44px;font:600 15px system-ui;background:#303036;color:#fff;border:0;border-radius:22px;padding:10px 15px;margin:4px 6px 4px 0;cursor:pointer}
      .sq-pair button.go{height:auto;color:#131313;background:#ff8425}
      .sq-pair input,.sq-pair code{display:block;width:100%;margin:4px 0;font:16px monospace;cursor:text;background:#0d0d10;border-radius:10px;padding:12px;overflow-wrap:anywhere;user-select:text;-webkit-user-select:text;box-sizing:border-box}
      .sq-pair summary{color:#ff9939;cursor:pointer;padding:12px 0}
      .sq-pair canvas{display:block;margin:0 auto;max-width:100%}
      .sq-pair[aria-busy=true] button:not(:first-child){opacity:.6}`;
      dialog=node(document.body,"dialog");
      dialog.className="sq-pair";
      dialog.setAttribute("aria-label","My Crate");
      dialog.onclose=()=>{ ++sequence; busy=false; clearTimeout(timer); dialog.replaceChildren(); };
      document.addEventListener("visibilitychange",()=>{ if(document.hidden && dialog.open) dialog.close(); });
    }
    dialog.showModal();
    title("My Crate");
    note("Checking your devices…");
    reload();
  };
  let pending;
  window.nativePair = send => data=>new Promise((resolve,reject)=>{
    if (pending) return reject();
    const timeout=setTimeout(()=>{pending=null;reject();},30000);
    pending=reply=>{clearTimeout(timeout);pending=null;resolve(reply);};
    send(data);
  });
  window.pairReply = reply=>pending?.(reply);
})();
