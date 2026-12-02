import "./style.css";
import { api, events } from "./shared/api";
import { createApp } from "./app";

createApp(document.getElementById("app")!, { api, events });
