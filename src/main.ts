import { createApp } from "vue";
import App from "./App.vue";
import { installFileDrop } from "./fileDrop";
import "./style.css";

const app = createApp(App);
installFileDrop(app);
app.mount("#app");
