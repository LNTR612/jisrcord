import { preEdit, preSend } from "./runtime.js";
export const addMessagePreSendListener = (fn) => (preSend.add(fn), fn);
export const removeMessagePreSendListener = (fn) => preSend.delete(fn);
export const addMessagePreEditListener = (fn) => (preEdit.add(fn), fn);
export const removeMessagePreEditListener = (fn) => preEdit.delete(fn);
