/** 表单内的IME确认归输入法处理；阻止组合中提交和WebKit遗留229确认键提交。 */
export function guardFormComposition(form: HTMLFormElement) {
  let composing = false;
  let imeEnter = false;
  const start = () => { composing = true; imeEnter = false; };
  const end = () => { composing = false; };
  const blur = () => { composing = false; imeEnter = false; };
  const submit = (event: SubmitEvent) => {
    if (composing || imeEnter) { event.preventDefault(); event.stopImmediatePropagation(); }
  };
  const keydown = (event: KeyboardEvent) => {
    imeEnter = event.key === 'Enter' && (composing || event.isComposing || event.keyCode === 229);
    if (!composing && !event.isComposing && event.keyCode === 229 && event.key === 'Enter') event.preventDefault();
  };
  const pointer = () => { if (!composing) imeEnter = false; };
  form.addEventListener('compositionstart', start);
  form.addEventListener('compositionend', end);
  form.addEventListener('focusout', blur);
  form.addEventListener('submit', submit, true);
  form.addEventListener('keydown', keydown);
  form.addEventListener('pointerdown', pointer);
  return {
    destroy() {
      form.removeEventListener('compositionstart', start);
      form.removeEventListener('compositionend', end);
      form.removeEventListener('focusout', blur);
      form.removeEventListener('submit', submit, true);
      form.removeEventListener('keydown', keydown);
      form.removeEventListener('pointerdown', pointer);
    },
  };
}
